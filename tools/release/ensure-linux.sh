#!/usr/bin/env bash
# Recover a missing Linux asset exclusively from its original attested main build.
set -euo pipefail

fail() {
    printf 'Linux release preparation failed. %s\n' "$*" >&2
    exit 1
}

[[ ${GITHUB_REF:-} == refs/heads/main && ${GH_REPO:-} == HaytamElbouhmidi/Bardwidth ]] ||
    fail 'Run the release workflow on the official main branch.'
[[ ${RELEASE_TAG:-} =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ && ${RELEASE_SHA:-} =~ ^[0-9a-f]{40}$ ]] ||
    fail 'Expected the exact stable tag and full release commit ID.'

file=Bardwidth-Linux-x64.tar.gz
workflow=.github/workflows/windows.yml
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
release_id=

check_release() {
    local current id tag count
    GITHUB_OUTPUT="$work/validated" python3 tools/release/resolve.py
    current=$(gh api "repos/$GH_REPO/releases/latest" --jq '
        select(.draft == false and .prerelease == false) |
        [.id, .tag_name, ([.assets[] | select(.name == "Bardwidth-Linux-x64.tar.gz")] | length)] | @tsv')
    IFS=$'\t' read -r id tag count <<< "$current"
    [[ $id =~ ^[1-9][0-9]*$ && $tag == "$RELEASE_TAG" && $count =~ ^[0-9]+$ ]] ||
        fail 'Latest release changed. Review it before retrying.'
    [[ -z $release_id || $release_id == "$id" ]] || fail 'The release was replaced during verification.'
    release_id=$id
    if [[ $count != 0 ]]; then
        printf 'Leaving the existing %s untouched for the Linux signing checks.\n' "$file"
        exit 0
    fi
}

check_release
endpoint="repos/$GH_REPO/actions/workflows/windows.yml/runs?branch=main&event=push&head_sha=$RELEASE_SHA&per_page=100"
deadline=$((SECONDS + 35 * 60))
run=
while (( SECONDS < deadline )); do
    runs=$(gh api "$endpoint" --jq '
        .workflow_runs[] | [.id, .path, .head_branch, .head_sha, .head_repository.full_name,
            .repository.full_name, .event, .status, (.conclusion // "-")] | @tsv')
    pending=false
    failed=false
    while IFS=$'\t' read -r id path branch sha head repo event status conclusion; do
        [[ $id =~ ^[1-9][0-9]*$ && $path == "$workflow" && $event == push && $branch == main &&
           $sha == "$RELEASE_SHA" && $repo == "$GH_REPO" && $head == "$GH_REPO" ]] || continue
        if [[ $status != completed ]]; then
            pending=true
        elif [[ $conclusion == success ]]; then
            run=$id
            break
        else
            failed=true
        fi
    done <<< "$runs"
    [[ -z $run ]] || break
    if [[ $failed == true && $pending == false ]]; then
        fail 'Desktop builds failed. Fix or rerun the original main push build, then retry this release.'
    fi
    printf 'Waiting for the main Desktop builds push run for %s.\n' "$RELEASE_SHA"
    sleep 20
done
[[ -n $run ]] || fail 'No successful matching push build within 35 minutes. Check Desktop builds and retry.'

printf 'Checking the Linux archive from https://github.com/%s/actions/runs/%s\n' "$GH_REPO" "$run"
gh run download "$run" --repo "$GH_REPO" -n Bardwidth-Linux-x64 --dir "$work/input" ||
    fail 'No retained Linux artifact. Rerun Desktop builds for the original main push or publish a new version.'
archive="$work/input/$file"
[[ -f $archive && ! -L $archive && -s $archive && $(stat -c %s "$archive") -le 268435456 ]] ||
    fail 'The Linux build artifact is missing, empty or oversized.'

# GitHub can briefly lag the completed build when indexing attestations.
for delay in 0 5 15; do
    sleep "$delay"
    if gh attestation verify "$archive" --repo "$GH_REPO" --signer-workflow "$GH_REPO/$workflow" \
        --source-ref refs/heads/main --source-digest "$RELEASE_SHA" --deny-self-hosted-runners; then
        break
    fi
    [[ $delay != 15 ]] || fail 'No matching build attestation. Check the main push build and retry.'
done
tar -xOzf "$archive" Bardwidth-Linux-x64/version.txt | cmp - <(printf '%s\n' "${RELEASE_TAG#v}") ||
    fail 'The archive version does not match the stable release.'
digest=$(sha256sum "$archive")
digest=sha256:${digest%% *}

# Recheck after the build wait. Upload without --clobber so a simultaneous upload wins safely.
check_release
gh release upload "$RELEASE_TAG" "$archive" --repo "$GH_REPO"
published=$(gh api "repos/$GH_REPO/releases/$release_id" --jq '
    [.assets[] | select(.name == "Bardwidth-Linux-x64.tar.gz" and .state == "uploaded")] |
    select(length == 1) | .[0].digest')
[[ $published == "$digest" ]] || fail 'Unexpected uploaded digest. Review the release before signing.'
printf 'Verified %s on %s against the attested build.\n' "$file" "$RELEASE_TAG"
