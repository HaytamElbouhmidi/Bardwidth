// Bardwidth v0.20.1 isolated local vision-language pilot v4
// Author: Haytam Elbouhmidi, Mechanical Engineer
#include "chat.h"
#include "common.h"
#include "ggml-backend.h"
#include "hash/hash.h"
#include "llama.h"
#include "mtmd-helper.h"
#include "mtmd.h"
#include "nlohmann/json.hpp"

extern "C" {
#include "hash/sha256/sha256.h"
}

#include <array>
#include <chrono>
#include <cmath>
#include <cstdio>
#include <filesystem>
#include <fstream>
#include <iomanip>
#include <memory>
#include <sstream>
#include <stdexcept>
#include <string>
#include <thread>
#include <vector>
#include <sched.h>
#include <sys/resource.h>

using json = nlohmann::json;
using Clock = std::chrono::steady_clock;
namespace fs = std::filesystem;

static constexpr const char * MANIFEST_SHA = "7e1de8889ca9af294d8b994e4277075cd10007d6bf56ff79093b5d54bd5a6b83";
static constexpr const char * PROMPT_SHA = "2ca145555c7b402a3d72e4e2f92621bde939a3cf165d02e65acd489ac3999d69";
static constexpr const char * RUNTIME_REVISION = "0f8f3d7b93ffb4db5b0ab5b159fe94b13d6593c9";

static double elapsed_ms(Clock::time_point start) {
    return std::chrono::duration<double, std::milli>(Clock::now() - start).count();
}

static std::string hex_bytes(const unsigned char * data, size_t length) {
    std::ostringstream out;
    out << std::hex << std::setfill('0');
    for (size_t i = 0; i < length; ++i) out << std::setw(2) << static_cast<unsigned>(data[i]);
    return out.str();
}

static std::string sha(const std::string & value) {
    return hash_sha256_hex(value.data(), value.size());
}

static std::string read_bounded(const fs::path & path, size_t limit) {
    if (!fs::is_regular_file(fs::symlink_status(path)) || fs::file_size(path) > limit) {
        throw std::runtime_error("Input is not a bounded regular file");
    }
    std::ifstream input(path, std::ios::binary);
    if (!input) throw std::runtime_error("Unable to open input");
    std::string value(static_cast<size_t>(fs::file_size(path)), '\0');
    input.read(value.data(), static_cast<std::streamsize>(value.size()));
    if (!input || input.peek() != std::char_traits<char>::eof()) {
        throw std::runtime_error("Input size changed while reading");
    }
    return value;
}

static void verify_model(const fs::path & path, uint64_t expected_bytes, const std::string & expected_sha) {
    if (expected_bytes == 0 || expected_bytes > 1024ULL * 1024ULL * 1024ULL ||
        !fs::is_regular_file(fs::symlink_status(path)) || fs::file_size(path) != expected_bytes) {
        throw std::runtime_error("Model file size or type mismatch");
    }
    std::ifstream input(path, std::ios::binary);
    if (!input) throw std::runtime_error("Unable to open model");
    sha256_t state;
    sha256_init(&state);
    std::array<unsigned char, 1024 * 1024> block;
    uint64_t total = 0;
    while (input) {
        input.read(reinterpret_cast<char *>(block.data()), block.size());
        const auto count = input.gcount();
        if (count > 0) {
            total += static_cast<uint64_t>(count);
            if (total > expected_bytes) throw std::runtime_error("Model grew while hashing");
            sha256_update(&state, block.data(), static_cast<size_t>(count));
        }
    }
    std::array<unsigned char, 32> digest;
    sha256_final(&state, digest.data());
    if (!input.eof() || total != expected_bytes || hex_bytes(digest.data(), digest.size()) != expected_sha) {
        throw std::runtime_error("Model checksum mismatch");
    }
}

static json usage() {
    rusage data{};
    if (getrusage(RUSAGE_SELF, &data)) throw std::runtime_error("Unable to read process usage");
    const double cpu_ms = (data.ru_utime.tv_sec + data.ru_stime.tv_sec) * 1000.0 +
                         (data.ru_utime.tv_usec + data.ru_stime.tv_usec) / 1000.0;
    return {{"process_cpu_ms", cpu_ms}, {"peak_rss_kib", data.ru_maxrss}};
}

struct Deadline {
    bool active = false;
    bool expired = false;
    size_t seen_nodes = 0;
    Clock::time_point end;

    void start(double prior_ms) {
        active = true;
        expired = false;
        seen_nodes = 0;
        end = Clock::now() + std::chrono::milliseconds(static_cast<int64_t>(std::max(0.0, 15000.0 - prior_ms)));
    }

    bool check() {
        if (active && Clock::now() >= end) expired = true;
        return expired;
    }
};

static bool abort_decode(void * user) {
    return static_cast<Deadline *>(user)->check();
}

static bool observe_vision(ggml_tensor *, bool ask, void * user) {
    auto & deadline = *static_cast<Deadline *>(user);
    if (ask) return deadline.check() || (++deadline.seen_nodes % 8 == 0);
    return !deadline.check();
}

static void emit(FILE * output, const json & item) {
    const std::string line = item.dump(-1, ' ', false, json::error_handler_t::replace) + "\n";
    if (std::fwrite(line.data(), 1, line.size(), output) != line.size() || std::fflush(output)) {
        throw std::runtime_error("Unable to persist research output");
    }
}

struct FileCloser {
    void operator()(FILE * file) const { std::fclose(file); }
};

static std::string trim_ascii(const std::string & value) {
    const auto start = value.find_first_not_of(" \t\r\n");
    if (start == std::string::npos) return "";
    return value.substr(start, value.find_last_not_of(" \t\r\n") - start + 1);
}

static std::string token_piece(const llama_vocab * vocab, llama_token token) {
    std::array<char, 256> stack;
    int32_t count = llama_token_to_piece(vocab, token, stack.data(), stack.size(), 0, true);
    if (count >= 0) return std::string(stack.data(), count);
    if (count < -65536) throw std::runtime_error("Unbounded token piece");
    std::string result(static_cast<size_t>(-count), '\0');
    count = llama_token_to_piece(vocab, token, result.data(), result.size(), 0, true);
    if (count < 0 || static_cast<size_t>(count) != result.size()) throw std::runtime_error("Token decoding failed");
    return result;
}

struct Probe {
    llama_model * model = nullptr;
    llama_context * context = nullptr;
    mtmd_context * vision = nullptr;
    llama_sampler * sampler = nullptr;
    const llama_vocab * vocab = nullptr;
    Deadline deadline;
    json config;
    std::string formatted;
    std::vector<uint8_t> prefix_state;
    std::vector<llama_token> prefix_tokens;
    llama_pos prefix_past = 0;
    llama_pos prefix_pos_min = -1;
    llama_pos prefix_pos_max = -1;
    size_t prefix_chunk_count = 0;
    std::string prefix_state_sha;

    struct Layout {
        size_t first_image = 0;
        size_t trailing_text_tokens = 0;
        std::vector<llama_token> tokens;
    };

    Layout layout(const mtmd_input_chunks * chunks) const {
        Layout result;
        const size_t count = mtmd_input_chunks_size(chunks);
        size_t images = 0;
        for (size_t i = 0; i < count; ++i) {
            const auto * chunk = mtmd_input_chunks_get(chunks, i);
            const auto type = mtmd_input_chunk_get_type(chunk);
            if (type == MTMD_INPUT_CHUNK_TYPE_IMAGE) {
                if (++images != 1) throw std::runtime_error("Expected exactly one fresh image chunk");
                result.first_image = i;
            } else if (type == MTMD_INPUT_CHUNK_TYPE_TEXT) {
                size_t length = 0;
                const auto * tokens = mtmd_input_chunk_get_tokens_text(chunk, &length);
                if (length && !tokens) throw std::runtime_error("Missing native text token array");
                if (!images && length) result.tokens.insert(result.tokens.end(), tokens, tokens + length);
                else if (images) result.trailing_text_tokens += length;
                if (i + 1 == count && (!images || !length)) {
                    throw std::runtime_error("A nonempty fresh trailing text chunk must produce final logits");
                }
            } else throw std::runtime_error("Unexpected media chunk type");
        }
        if (images != 1 || result.first_image == 0 || result.tokens.empty() || !result.trailing_text_tokens ||
            mtmd_input_chunk_get_type(mtmd_input_chunks_get(chunks, count - 1)) != MTMD_INPUT_CHUNK_TYPE_TEXT) {
            throw std::runtime_error("Invalid constant-prefix and fresh-image layout");
        }
        return result;
    }

    json prepare_prefix(const std::vector<unsigned char> & pixels, uint32_t width, uint32_t height) {
        if (!prefix_state.empty() || deadline.active) throw std::runtime_error("Prefix can only be prepared once before capture");
        const auto started = Clock::now();
        llama_memory_clear(llama_get_memory(context), true);
        llama_sampler_reset(sampler);
        mtmd::bitmap_ptr bitmap(mtmd_bitmap_init(width, height, pixels.data()));
        mtmd::input_chunks chunks(mtmd_input_chunks_init());
        const mtmd_bitmap * bitmap_array[] = {bitmap.get()};
        const mtmd_input_text text{formatted.data(), formatted.size(), true, true};
        if (!bitmap || mtmd_tokenize(vision, chunks.ptr.get(), &text, bitmap_array, 1)) {
            throw std::runtime_error("Prefix tokenization failed");
        }
        const auto structure = layout(chunks.ptr.get());
        prefix_tokens = structure.tokens;
        prefix_chunk_count = structure.first_image;
        json trailing_template_tokens = json::array();
        for (size_t i = prefix_chunk_count + 1; i < mtmd_input_chunks_size(chunks.ptr.get()); ++i) {
            const auto * chunk = mtmd_input_chunks_get(chunks.ptr.get(), i);
            if (mtmd_input_chunk_get_type(chunk) != MTMD_INPUT_CHUNK_TYPE_TEXT) {
                throw std::runtime_error("Unexpected media after the single fresh image");
            }
            size_t length = 0;
            const auto * tokens = mtmd_input_chunk_get_tokens_text(chunk, &length);
            for (size_t j = 0; j < length; ++j) {
                trailing_template_tokens.push_back({{"id", tokens[j]}, {"piece", token_piece(vocab, tokens[j])}});
            }
        }
        for (size_t i = 0; i < prefix_chunk_count; ++i) {
            const auto * chunk = mtmd_input_chunks_get(chunks.ptr.get(), i);
            if (mtmd_helper_eval_chunk_single(vision, context, chunk, prefix_past, 0, 512, false, &prefix_past)) {
                throw std::runtime_error("Constant prefix evaluation failed");
            }
        }
        prefix_pos_min = llama_memory_seq_pos_min(llama_get_memory(context), 0);
        prefix_pos_max = llama_memory_seq_pos_max(llama_get_memory(context), 0);
        if (prefix_past <= 0 || prefix_pos_max != prefix_past - 1) {
            throw std::runtime_error("Prefix memory position mismatch");
        }
        const size_t bytes = llama_state_get_size(context);
        if (bytes == 0 || bytes > 256 * 1024 * 1024) throw std::runtime_error("Unbounded prefix state");
        prefix_state.resize(bytes);
        if (llama_state_get_data(context, prefix_state.data(), prefix_state.size()) != prefix_state.size()) {
            throw std::runtime_error("Complete prefix state serialization failed");
        }
        prefix_state_sha = hash_sha256_hex(prefix_state.data(), prefix_state.size());
        llama_memory_clear(llama_get_memory(context), true);
        return {{"type", "prefix_preparation"}, {"prefix_prepare_ms", elapsed_ms(started)},
                {"prefix_text_tokens", prefix_tokens.size()}, {"prefix_token_ids", prefix_tokens},
                {"prefix_chunks", prefix_chunk_count}, {"prefix_n_past", prefix_past},
                {"trailing_native_template_tokens", trailing_template_tokens},
                {"prefix_memory_pos_min", prefix_pos_min}, {"prefix_memory_pos_max", prefix_pos_max},
                {"serialized_state_bytes", prefix_state.size()}, {"serialized_state_sha256", prefix_state_sha},
                {"state_scope", "Immutable constant text only. Complete attention and recurrent memory. No prior image or sampled output."},
                {"output_scope", "Runtime state excludes logits. Every sample evaluates a fresh image and nonempty trailing text before sampling."}};
    }

    void restore_prefix() {
        if (prefix_state.empty() || llama_state_set_data(context, prefix_state.data(), prefix_state.size()) != prefix_state.size()) {
            throw std::runtime_error("Complete prefix state restoration failed");
        }
        if (llama_memory_seq_pos_min(llama_get_memory(context), 0) != prefix_pos_min ||
            llama_memory_seq_pos_max(llama_get_memory(context), 0) != prefix_pos_max) {
            throw std::runtime_error("Restored prefix memory positions differ");
        }
    }

    ~Probe() {
        if (sampler) llama_sampler_free(sampler);
        if (vision) mtmd_free(vision);
        if (context) llama_free(context);
        if (model) llama_model_free(model);
    }

    json sample(const json & row, const std::vector<unsigned char> * synthetic,
                bool use_prefix, std::vector<float> * first_logits) {
        const auto started = Clock::now();
        const auto before_usage = usage();
        const double capture_ms = row.value("capture_and_matte_ms", 0.0);
        deadline.start(capture_ms);
        json result = {{"type", synthetic ? "canary" : "prediction"}, {"index", row.value("index", -1)},
                       {"input_shape", row["input_shape"]}, {"input_sha256", row["input_sha256"]},
                       {"capture_and_matte_ms", capture_ms}};
        std::string raw_output;
        std::string stop = "error";
        double preprocess_ms = 0.0, encode_ms = 0.0, prefill_ms = 0.0, generate_ms = 0.0, logprob_ms = 0.0;
        double restore_ms = 0.0, prefix_prefill_ms = 0.0, image_prefill_ms = 0.0, suffix_prefill_ms = 0.0;
        size_t evaluated_text_tokens = 0;
        result["prefix_cache_used"] = use_prefix;
        if (first_logits) first_logits->clear();
        size_t image_tokens = 0, text_tokens = 0, image_chunks = 0;
        json generated = json::array();
        json selected_tokens = json::array();
        try {
            llama_memory_clear(llama_get_memory(context), true);
            llama_sampler_reset(sampler);
            const auto shape = row.at("input_shape");
            const auto width = shape.at(0).get<uint32_t>();
            const auto height = shape.at(1).get<uint32_t>();
            if (shape.at(2) != 3 || width == 0 || height == 0 || width > 4096 || height > 4096) {
                throw std::runtime_error("Invalid captured RGB shape");
            }
            std::string file_bytes;
            const unsigned char * pixels = nullptr;
            size_t byte_count = 0;
            if (synthetic) {
                pixels = synthetic->data();
                byte_count = synthetic->size();
            } else {
                file_bytes = read_bounded(row.at("input_file").get<std::string>(), 16 * 1024 * 1024);
                pixels = reinterpret_cast<const unsigned char *>(file_bytes.data());
                byte_count = file_bytes.size();
            }
            if (byte_count != static_cast<size_t>(width) * height * 3 ||
                hash_sha256_hex(pixels, byte_count) != row.at("input_sha256").get<std::string>()) {
                throw std::runtime_error("Captured RGB checksum or size mismatch");
            }
            mtmd::bitmap_ptr bitmap(mtmd_bitmap_init(width, height, pixels));
            if (!bitmap) throw std::runtime_error("Unable to initialize RGB image");
            mtmd::input_chunks chunks(mtmd_input_chunks_init());
            const mtmd_bitmap * bitmap_array[] = {bitmap.get()};
            const mtmd_input_text text{formatted.data(), formatted.size(), true, true};
            if (mtmd_tokenize(vision, chunks.ptr.get(), &text, bitmap_array, 1)) {
                throw std::runtime_error("Native image or prompt tokenization failed");
            }
            const size_t count = mtmd_input_chunks_size(chunks.ptr.get());
            for (size_t i = 0; i < count; ++i) {
                const auto * chunk = mtmd_input_chunks_get(chunks.ptr.get(), i);
                const auto type = mtmd_input_chunk_get_type(chunk);
                if (type == MTMD_INPUT_CHUNK_TYPE_TEXT) text_tokens += mtmd_input_chunk_get_n_tokens(chunk);
                else if (type == MTMD_INPUT_CHUNK_TYPE_IMAGE) {
                    image_tokens += mtmd_input_chunk_get_n_tokens(chunk);
                    ++image_chunks;
                } else throw std::runtime_error("Unexpected non-image media");
            }
            if (!image_tokens || image_tokens > config.at("hard_image_token_cap").get<size_t>() ||
                image_tokens + text_tokens + 8 > config.at("context_tokens").get<size_t>()) {
                throw std::runtime_error("Actual image or context token count exceeds frozen cap");
            }
            const auto structure = layout(chunks.ptr.get());
            if (structure.tokens != prefix_tokens || structure.first_image != prefix_chunk_count) {
                throw std::runtime_error("Current prefix token IDs differ from the immutable snapshot");
            }
            if (use_prefix) {
                const auto restore_started = Clock::now();
                restore_prefix();
                restore_ms = elapsed_ms(restore_started);
            }
            result["prefix_n_past"] = prefix_past;
            result["prefix_memory_pos_max"] = prefix_pos_max;
            result["trailing_text_tokens"] = structure.trailing_text_tokens;
            preprocess_ms = elapsed_ms(started);
            llama_pos past = use_prefix ? prefix_past : 0;
            for (size_t i = use_prefix ? prefix_chunk_count : 0; i < count; ++i) {
                if (deadline.check()) break;
                const auto * chunk = mtmd_input_chunks_get(chunks.ptr.get(), i);
                const auto type = mtmd_input_chunk_get_type(chunk);
                if (type == MTMD_INPUT_CHUNK_TYPE_IMAGE) {
                    const auto encode_started = Clock::now();
                    const int rc = mtmd_encode_chunk(vision, chunk);
                    encode_ms += elapsed_ms(encode_started);
                    if (deadline.check()) break;
                    if (rc) throw std::runtime_error("Vision encoder failed");
                    const auto prefill_started = Clock::now();
                    const int decode_rc = mtmd_helper_decode_image_chunk(vision, context, chunk,
                        mtmd_get_output_embd(vision), past, 0, 512, &past, nullptr, nullptr);
                    const double part_ms = elapsed_ms(prefill_started);
                    prefill_ms += part_ms;
                    image_prefill_ms += part_ms;
                    if (deadline.check()) break;
                    if (decode_rc) throw std::runtime_error("Image embedding prefill failed");
                } else {
                    const auto prefill_started = Clock::now();
                    const int rc = mtmd_helper_eval_chunk_single(vision, context, chunk, past, 0, 512,
                                                                i + 1 == count, &past);
                    const double part_ms = elapsed_ms(prefill_started);
                    prefill_ms += part_ms;
                    if (i < prefix_chunk_count) prefix_prefill_ms += part_ms;
                    else suffix_prefill_ms += part_ms;
                    evaluated_text_tokens += mtmd_input_chunk_get_n_tokens(chunk);
                    if (deadline.check()) break;
                    if (rc) throw std::runtime_error("Text prefill failed");
                }
            }
            if (!deadline.check()) {
                const float * logits = llama_get_logits_ith(context, -1);
                const int32_t vocabulary_size = llama_vocab_n_tokens(vocab);
                if (!logits || vocabulary_size <= 0) throw std::runtime_error("Missing fresh-image final logits");
                for (int32_t i = 0; i < vocabulary_size; ++i) {
                    if (!std::isfinite(logits[i])) throw std::runtime_error("Non-finite fresh-image final logits");
                }
                result["first_step_logits_sha256"] = hash_sha256_hex(logits, vocabulary_size * sizeof(float));
                result["first_step_logits_count"] = vocabulary_size;
                if (first_logits) first_logits->assign(logits, logits + vocabulary_size);
                result["final_prefill_n_past"] = past;
                const auto generate_started = Clock::now();
                common_batch batch(context);
                stop = "max_tokens";
                for (int step = 0; step < 8; ++step) {
                    if (deadline.check()) break;
                    const auto probability_started = Clock::now();
                    const float * logits = llama_get_logits_ith(context, -1);
                    const int32_t vocabulary_size = llama_vocab_n_tokens(vocab);
                    if (!logits || vocabulary_size <= 0) throw std::runtime_error("Missing pre-sampling logits");
                    double maximum = -INFINITY;
                    for (int32_t id = 0; id < vocabulary_size; ++id) maximum = std::max(maximum, static_cast<double>(logits[id]));
                    if (!std::isfinite(maximum)) throw std::runtime_error("Invalid pre-sampling logits");
                    double exponential_sum = 0.0;
                    for (int32_t id = 0; id < vocabulary_size; ++id) exponential_sum += std::exp(static_cast<double>(logits[id]) - maximum);
                    const double log_normalizer = maximum + std::log(exponential_sum);
                    const llama_token token = llama_sampler_sample(sampler, context, -1);
                    if (token < 0 || token >= vocabulary_size || !std::isfinite(logits[token]) || !std::isfinite(log_normalizer)) {
                        throw std::runtime_error("Invalid selected-token log probability");
                    }
                    const std::string piece = token_piece(vocab, token);
                    selected_tokens.push_back({{"id", token}, {"piece", piece},
                        {"piece_hex", hex_bytes(reinterpret_cast<const unsigned char *>(piece.data()), piece.size())},
                        {"raw_logit", logits[token]},
                        {"raw_log_probability", static_cast<double>(logits[token]) - log_normalizer},
                        {"end_of_generation", llama_vocab_is_eog(vocab, token)}});
                    logprob_ms += elapsed_ms(probability_started);
                    generated.push_back(token);
                    if (llama_vocab_is_eog(vocab, token)) {
                        stop = "end_of_generation";
                        break;
                    }
                    raw_output += piece;
                    batch.clear();
                    batch.add(token, past++, 0, true);
                    if (llama_process(context, LLAMA_PROCESS_TYPE_DECODE, batch.get())) {
                        if (!deadline.check()) throw std::runtime_error("Generated-token decode failed");
                        break;
                    }
                }
                generate_ms = elapsed_ms(generate_started);
            }
        } catch (const std::exception & error) {
            result["error"] = error.what();
            stop = "error";
        }
        if (deadline.check()) stop = "timeout";
        deadline.active = false;
        const double model_ms = elapsed_ms(started);
        const double total_ms = model_ms + capture_ms;
        const std::string label = trim_ascii(raw_output);
        const bool recognized = label == "MAP" || label == "MENU" || label == "PLANNING" || label == "OTHER";
        const bool accepted = stop == "end_of_generation" && recognized;
        result["raw_output"] = raw_output;
        result["raw_output_hex"] = hex_bytes(reinterpret_cast<const unsigned char *>(raw_output.data()), raw_output.size());
        result["stop_reason"] = stop;
        result["generated_token_ids"] = generated;
        result["selected_tokens"] = selected_tokens;
        result["selected_token_probability_scope"] = "Raw pre-sampling model log probabilities, diagnostic and not calibrated correctness probabilities";
        result["diagnostic_label"] = accepted ? json(label) : json(nullptr);
        result["strict_reader_time_eligible"] = accepted && total_ms < 2400.0;
        result["strict_reader_label"] = accepted && total_ms < 2400.0 ? json(label) : json(nullptr);
        result["model_pipeline_ms"] = model_ms;
        result["summed_fixture_capture_and_model_ms"] = total_ms;
        result["native_preprocessing_and_input_ms"] = preprocess_ms;
        result["vision_encoder_ms"] = encode_ms;
        result["language_prefill_ms"] = prefill_ms;
        result["prefix_restore_ms"] = restore_ms;
        result["constant_prefix_prefill_ms"] = prefix_prefill_ms;
        result["image_embedding_prefill_ms"] = image_prefill_ms;
        result["trailing_text_prefill_ms"] = suffix_prefill_ms;
        result["evaluated_text_tokens"] = evaluated_text_tokens;
        result["generation_ms"] = generate_ms;
        result["log_probability_diagnostic_ms_included_in_generation"] = logprob_ms;
        result["actual_image_tokens"] = image_tokens;
        result["text_tokens"] = text_tokens;
        result["image_chunks"] = image_chunks;
        const auto tile_unit = config.at("image_tile_token_unit").get<size_t>();
        result["derived_image_tiles_including_overview"] = tile_unit && image_tokens % tile_unit == 0
            ? json(image_tokens / tile_unit) : json(nullptr);
        const auto after_usage = usage();
        result["process_cpu_ms"] = after_usage["process_cpu_ms"].get<double>() - before_usage["process_cpu_ms"].get<double>();
        result["peak_rss_kib"] = after_usage["peak_rss_kib"];
        return result;
    }
};

int main(int argc, char ** argv) {
    try {
        if (argc != 6 || (std::string(argv[5]) != "pilot" && std::string(argv[5]) != "calibration")) {
            throw std::runtime_error("Expected candidate config, capture inputs, prompt, new JSONL output and calibration or pilot mode");
        }
        const std::string config_bytes = read_bounded(argv[1], 64 * 1024);
        const std::string capture_bytes = read_bounded(argv[2], 2 * 1024 * 1024);
        const std::string prompt = read_bounded(argv[3], 16 * 1024);
        const json config = json::parse(config_bytes);
        const json capture = json::parse(capture_bytes);
        const bool calibration = std::string(argv[5]) == "calibration";
        const int cap = config.at("image_max_tokens").get<int>();
        const char * expected_mode = calibration ? "synthetic_calibration" : "selected_native_pilot";
        if (capture.at("manifest_sha256") != MANIFEST_SHA || sha(prompt) != PROMPT_SHA ||
            capture.at("samples").size() != 54 || config.at("threads") != 2 || config.at("context_tokens") != 1024 ||
            config.at("image_min_tokens") != 32 || (cap != 64 && cap != 96 && cap != 128) ||
            config.at("hard_image_token_cap") != cap || config.at("experiment_mode") != expected_mode) {
            throw std::runtime_error("Frozen pilot contract mismatch");
        }
        for (size_t i = 0; i < capture.at("samples").size(); ++i) {
            const auto & row = capture.at("samples").at(i);
            if (row.at("index") != i) throw std::runtime_error("Capture order mismatch");
            const double capture_ms = row.at("capture_and_matte_ms").get<double>();
            if (!std::isfinite(capture_ms) || capture_ms < 0.0) throw std::runtime_error("Invalid capture duration");
        }
        std::unique_ptr<FILE, FileCloser> output(std::fopen(argv[4], "wx"));
        if (!output) throw std::runtime_error("Output already exists or cannot be created");
        const auto verify_started = Clock::now();
        verify_model(config.at("model_path").get<std::string>(), config.at("model_bytes").get<uint64_t>(),
                     config.at("model_sha256").get<std::string>());
        verify_model(config.at("projector_path").get<std::string>(), config.at("projector_bytes").get<uint64_t>(),
                     config.at("projector_sha256").get<std::string>());
        const double verification_ms = elapsed_ms(verify_started);
        cpu_set_t affinity;
        CPU_ZERO(&affinity);
        const int available_cpus = sched_getaffinity(0, sizeof(affinity), &affinity) == 0 ? CPU_COUNT(&affinity) : -1;
        llama_backend_init();
        ggml_backend_load_all();
        Probe probe;
        probe.config = config;
        const auto load_started = Clock::now();
        auto model_params = llama_model_default_params();
        model_params.n_gpu_layers = 0;
        model_params.load_mode = LLAMA_LOAD_MODE_MMAP;
        model_params.lazy_mode = LLAMA_LAZY_MODE_OFF;
        probe.model = llama_model_load_from_file(config.at("model_path").get<std::string>().c_str(), model_params);
        if (!probe.model) throw std::runtime_error("Language model load failed");
        auto context_params = llama_context_default_params();
        context_params.n_ctx = 1024;
        context_params.n_batch = 512;
        context_params.n_ubatch = 512;
        context_params.n_threads = 2;
        context_params.n_threads_batch = 2;
        context_params.offload_kqv = false;
        context_params.op_offload = false;
        context_params.abort_callback = abort_decode;
        context_params.abort_callback_data = &probe.deadline;
        probe.context = llama_init_from_model(probe.model, context_params);
        if (!probe.context) throw std::runtime_error("Language context creation failed");
        auto vision_params = mtmd_context_params_default();
        vision_params.use_gpu = false;
        vision_params.print_timings = false;
        vision_params.n_threads = 2;
        vision_params.warmup = false;
        vision_params.image_min_tokens = config.at("image_min_tokens");
        vision_params.image_max_tokens = config.at("image_max_tokens");
        vision_params.cb_eval = observe_vision;
        vision_params.cb_eval_user_data = &probe.deadline;
        probe.vision = mtmd_init_from_file(config.at("projector_path").get<std::string>().c_str(), probe.model, vision_params);
        if (!probe.vision || !mtmd_support_vision(probe.vision)) throw std::runtime_error("Vision projector load failed");
        const double load_ms = elapsed_ms(load_started);
        probe.vocab = llama_model_get_vocab(probe.model);
        probe.sampler = llama_sampler_init_greedy();
        const char * template_source = llama_model_chat_template(probe.model, nullptr);
        if (!template_source || sha(template_source) != config.at("chat_template_sha256")) {
            throw std::runtime_error("Embedded chat-template checksum mismatch");
        }
        auto templates = common_chat_templates_init(probe.model, "");
        common_chat_templates_inputs inputs;
        common_chat_msg message;
        message.role = "user";
        message.content = prompt + "\n" + std::string(mtmd_default_marker());
        inputs.messages.push_back(message);
        inputs.use_jinja = true;
        inputs.enable_thinking = false;
        inputs.add_generation_prompt = true;
        inputs.now = std::chrono::system_clock::time_point{};
        probe.formatted = common_chat_templates_apply(templates.get(), inputs).prompt.str();
        emit(output.get(), {{"type", "metadata"}, {"version", "0.20.1"},
             {"author", "Haytam Elbouhmidi, Mechanical Engineer"}, {"candidate", config},
             {"runtime_revision", RUNTIME_REVISION}, {"candidate_config_sha256", sha(config_bytes)},
             {"capture_inputs_sha256", sha(capture_bytes)}, {"manifest_sha256", MANIFEST_SHA},
             {"prompt_sha256", PROMPT_SHA}, {"chat_template_sha256", sha(template_source)},
             {"rendered_prompt", probe.formatted}, {"rendered_prompt_sha256", sha(probe.formatted)},
             {"cold_model_and_context_load_ms", load_ms}, {"model_checksum_verification_ms", verification_ms},
             {"cold_load_scope", "New process initialization after checksum verification. Operating-system page cache is not controlled."},
             {"available_affinity_cpus", available_cpus}, {"hardware_concurrency", std::thread::hardware_concurrency()},
             {"native_system_info", llama_print_system_info()}, {"load_memory", usage()},
             {"experiment", "Instruction-first prefix cache with full hybrid-memory restore and fresh image"},
             {"reported_decoder_threads", llama_n_threads(probe.context)},
             {"reported_batch_threads", llama_n_threads_batch(probe.context)},
             {"prior_v1_outputs_unchanged", true},
             {"vision_deadline_check", "Cooperative graph scheduler checks at every eighth node and between chunks"},
             {"timing_scope", "Warm model pipeline plus separately measured fixture capture. Prior OCR and physical provider latency are excluded, so eligibility is necessary but not sufficient for live use."}});
        constexpr uint32_t width = 1280, height = 720;
        std::vector<unsigned char> pixels_a(width * height * 3, 127);
        std::vector<unsigned char> pixels_b(width * height * 3);
        for (uint32_t y = 0; y < height; ++y) {
            for (uint32_t x = 0; x < width; ++x) {
                for (uint32_t c = 0; c < 3; ++c) {
                    pixels_b[(static_cast<size_t>(y) * width + x) * 3 + c] = (x * 13 + y * 7 + c * 31) % 256;
                }
            }
        }
        const json row_a = {{"index", -101}, {"input_shape", {width, height, 3}},
                            {"input_sha256", hash_sha256_hex(pixels_a.data(), pixels_a.size())},
                            {"capture_and_matte_ms", 0.0}};
        const json row_b = {{"index", -102}, {"input_shape", {width, height, 3}},
                            {"input_sha256", hash_sha256_hex(pixels_b.data(), pixels_b.size())},
                            {"capture_and_matte_ms", 0.0}};
        emit(output.get(), probe.prepare_prefix(pixels_a, width, height));
        json warmup = probe.sample(row_a, &pixels_a, true, nullptr);
        warmup["canary_step"] = "cached_warmup_a";
        emit(output.get(), warmup);
        std::vector<float> uncached_logits, cached_logits;
        json uncached = probe.sample(row_a, &pixels_a, false, &uncached_logits);
        uncached["canary_step"] = "uncached_a_reference";
        emit(output.get(), uncached);
        json distractor = probe.sample(row_b, &pixels_b, true, nullptr);
        distractor["canary_step"] = "cached_b_intervening_image";
        emit(output.get(), distractor);
        json cached = probe.sample(row_a, &pixels_a, true, &cached_logits);
        cached["canary_step"] = "cached_a_after_b";
        emit(output.get(), cached);
        const auto persist_logits = [&](const std::vector<float> & values, const char * suffix) {
            const std::string path = std::string(argv[4]) + suffix;
            std::unique_ptr<FILE, FileCloser> file(std::fopen(path.c_str(), "wx"));
            if (!file || values.empty() || std::fwrite(values.data(), sizeof(float), values.size(), file.get()) != values.size() ||
                std::fflush(file.get())) throw std::runtime_error("Unable to persist complete first-step logits");
            return json{{"path", path}, {"float32_values", values.size()},
                        {"byte_order", "Little endian on this x86_64 research host"},
                        {"sha256", hash_sha256_hex(values.data(), values.size() * sizeof(float))}};
        };
        bool equal_logits = !uncached_logits.empty() && uncached_logits.size() == cached_logits.size();
        double max_abs = 0.0, square_sum = 0.0;
        if (equal_logits) {
            for (size_t i = 0; i < uncached_logits.size(); ++i) {
                const double difference = static_cast<double>(uncached_logits[i]) - cached_logits[i];
                max_abs = std::max(max_abs, std::abs(difference));
                square_sum += difference * difference;
            }
            equal_logits = uncached.at("first_step_logits_sha256") == cached.at("first_step_logits_sha256");
        }
        const bool outputs_equal = uncached["stop_reason"] == "end_of_generation" &&
            cached["stop_reason"] == "end_of_generation" &&
            uncached["generated_token_ids"] == cached["generated_token_ids"] &&
            uncached["raw_output_hex"] == cached["raw_output_hex"];
        const bool snapshot_unchanged = hash_sha256_hex(probe.prefix_state.data(), probe.prefix_state.size()) == probe.prefix_state_sha;
        const bool intervening_image_completed = distractor["stop_reason"] == "end_of_generation" &&
            !distractor.contains("error") && distractor.value("image_chunks", 0) == 1 &&
            distractor.value("actual_image_tokens", 0) > 0 &&
            distractor.contains("first_step_logits_sha256") && distractor.value("first_step_logits_count", 0) > 0 &&
            distractor.value("final_prefill_n_past", 0) > probe.prefix_past;
        const bool distinct_inputs = row_a["input_sha256"] != row_b["input_sha256"];
        const bool equivalent = equal_logits && outputs_equal && snapshot_unchanged &&
                                intervening_image_completed && distinct_inputs;
        json comparison = {{"type", "canary_equivalence"}, {"test", "A uncached versus A cached after different image B"},
            {"first_step_logits_bit_identical", equal_logits}, {"first_step_logits_max_absolute_difference", max_abs},
            {"first_step_logits_rmse", uncached_logits.empty() ? json(nullptr) : json(std::sqrt(square_sum / uncached_logits.size()))},
            {"all_generated_tokens_and_stop_identical", outputs_equal}, {"immutable_prefix_snapshot_unchanged", snapshot_unchanged},
            {"intervening_different_image_completed", intervening_image_completed},
            {"synthetic_input_hashes_distinct", distinct_inputs},
            {"full_state_restore_equivalence_pass", equivalent},
            {"timing_scope", "Synthetic 1280x720 RGB only. Zero fixture-capture cost and no prior OCR cost. No gameplay accuracy claim."}};
        if (!uncached_logits.empty()) comparison["uncached_logits"] = persist_logits(uncached_logits, ".uncached-a.f32");
        if (!cached_logits.empty()) comparison["cached_logits"] = persist_logits(cached_logits, ".cached-a.f32");
        emit(output.get(), comparison);
        const int expected_image_tokens = cap == 64 ? 60 : (cap == 96 ? 91 : 120);
        const bool exact_image_budget = warmup.value("image_chunks", 0) == 1 &&
            uncached.value("image_chunks", 0) == 1 && distractor.value("image_chunks", 0) == 1 &&
            cached.value("image_chunks", 0) == 1 &&
            warmup.value("actual_image_tokens", 0) == expected_image_tokens &&
            uncached.value("actual_image_tokens", 0) == expected_image_tokens &&
            distractor.value("actual_image_tokens", 0) == expected_image_tokens &&
            cached.value("actual_image_tokens", 0) == expected_image_tokens;
        const bool distinct_image_logits = distractor.contains("first_step_logits_sha256") &&
            uncached.contains("first_step_logits_sha256") &&
            distractor.at("first_step_logits_sha256") != uncached.at("first_step_logits_sha256");
        if (!equivalent || !exact_image_budget || !distinct_image_logits || warmup.at("diagnostic_label") != "OTHER" ||
            uncached.at("diagnostic_label") != "OTHER" || distractor.at("diagnostic_label") != "OTHER" ||
            cached.at("diagnostic_label") != "OTHER" ||
            distractor.at("model_pipeline_ms").get<double>() >= 1600.0 ||
            cached.at("model_pipeline_ms").get<double>() >= 1600.0) {
            emit(output.get(), {{"type", "pilot_blocked"}, {"reason", "Synthetic gate failed before gameplay inference"}});
            return 2;
        }
        if (calibration) {
            emit(output.get(), {{"type", "complete"}, {"mode", "synthetic_calibration"},
                {"rows", 0}, {"synthetic_observations", 4}, {"final_memory", usage()}});
            return 0;
        }
        for (const auto & row : capture.at("samples")) {
            emit(output.get(), probe.sample(row, nullptr, true, nullptr));
        }
        emit(output.get(), {{"type", "complete"}, {"mode", "selected_native_pilot"}, {"rows", 54}, {"final_memory", usage()}});
        return 0;
    } catch (const std::exception & error) {
        std::fprintf(stderr, "pilot failure: %s\n", error.what());
        return 1;
    }
}
