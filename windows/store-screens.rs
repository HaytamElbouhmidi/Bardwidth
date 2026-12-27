// Appended to the sample fixture in a temporary Windows test checkout.
// Only the player's own egui output is rendered. There is no desktop capture.
#[test]
#[ignore = "Run via the Windows Store screenshots workflow"]
fn store_screens() {
    use egui_wgpu::{Renderer, ScreenDescriptor};
    const STORE: [u32; 2] = [1600, 900];
    const COMPACT: [u32; 2] = [960, 600];
    const CREDITS: &str = "layout-checks/credits-960x600.png";
    const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
    let out = PathBuf::from(std::env::var_os("BARDWIDTH_SCREENSHOT_DIR").unwrap());
    std::fs::create_dir(&out).unwrap();
    std::fs::create_dir(out.join("layout-checks")).unwrap();
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
        backends: wgpu::Backends::DX12,
        ..Default::default()
    });
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        force_fallback_adapter: true,
        ..Default::default()
    })).or_else(|| pollster::block_on(instance.request_adapter(&Default::default())))
        .expect("A Windows Direct3D 12 adapter, including WARP, is required");
    let (device, queue) = pollster::block_on(adapter.request_device(
        &wgpu::DeviceDescriptor::default(), None,
    )).unwrap();
    let screens = [
        ("01-now-playing.png", Tab::NowPlaying, AppearanceMode::Dark),
        ("02-game-sync.png", Tab::Games, AppearanceMode::Light),
        ("03-queue.png", Tab::Queue, AppearanceMode::Dark),
        ("04-audio.png", Tab::Settings, AppearanceMode::Light),
        ("05-library.png", Tab::Library, AppearanceMode::Light),
        ("06-playlists.png", Tab::Playlists, AppearanceMode::Dark),
        ("07-appearance.png", Tab::Settings, AppearanceMode::Dark),
        ("08-credits.png", Tab::Settings, AppearanceMode::Light),
    ];
    // Keep the compact regression check separate from the Store listing images.
    let credits = (CREDITS, Tab::Settings, AppearanceMode::Dark);
    for (file, tab, mode) in screens.into_iter().chain([credits]) {
        let [width, height] = if file == CREDITS { COMPACT } else { STORE };
        assert_eq!((width * 4) % wgpu::COPY_BYTES_PER_ROW_ALIGNMENT, 0);
        let size = wgpu::Extent3d { width, height, depth_or_array_layers: 1 };
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Bardwidth sample window"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let target = texture.create_view(&Default::default());
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(width * height * 4),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let ctx = Context::default();
        let mut view = sample_view();
        let prefs = AppearancePreferences {
            mode, theme: AppearanceTheme::Green, custom_accent: None, animations_enabled: true,
        };
        Arc::make_mut(&mut view.db).appearance = prefs;
        if tab == Tab::Queue {
            Arc::make_mut(&mut view.db).queue("sample:trail".into(), true);
            view.next = Some("sample:trail".into());
            view.auto_queue.retain(|id| id != "sample:trail");
        }
        let mut app = fixture_app(&ctx, &view);
        app.tab = tab;
        app.settings_section = match file {
            CREDITS | "08-credits.png" => SettingsSection::Credits,
            "07-appearance.png" => SettingsSection::Appearance,
            _ => SettingsSection::Audio,
        };
        assert!(app.state.sample);
        let mut renderer = Renderer::new(&device, FORMAT, None, 1, false);
        let mut output = FullOutput::default();
        // Allow the production layout, fonts and page transition to settle.
        for frame in 0..60 {
            output = ctx.run(RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width as f32, height as f32))),
                time: Some(frame as f64 / 60.),
                focused: true,
                ..Default::default()
            }, |ctx| app.paint(ctx, &view));
            for (id, delta) in &output.textures_delta.set {
                renderer.update_texture(&device, &queue, *id, delta);
            }
            if frame < 59 {
                for id in &output.textures_delta.free {
                    renderer.free_texture(id);
                }
            }
        }
        assert_eq!(output.pixels_per_point, 1.);
        if file == CREDITS {
            for label in ["Cover artists", "GitHub", "Ko-fi", "Patreon"] {
                assert!(output.shapes.iter().any(|clipped| {
                    shape_text_rect(&clipped.shape, label)
                        .is_some_and(|rect| clipped.clip_rect.contains_rect(rect))
                }), "{label} must be fully visible in the compact Credits view");
            }
        }
        let jobs = ctx.tessellate(output.shapes, output.pixels_per_point);
        let screen = ScreenDescriptor { size_in_pixels: [width, height], pixels_per_point: 1. };
        let mut encoder = device.create_command_encoder(&Default::default());
        let commands = renderer.update_buffers(&device, &queue, &mut encoder, &jobs, &screen);
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                occlusion_query_set: None,
                timestamp_writes: None,
            }).forget_lifetime();
            renderer.render(&mut pass, &jobs, &screen);
        }
        encoder.copy_texture_to_buffer(texture.as_image_copy(), wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0, bytes_per_row: Some(width * 4), rows_per_image: None,
            },
        }, size);
        queue.submit(commands.into_iter().chain([encoder.finish()]));
        let slice = buffer.slice(..);
        let (tx, rx) = mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |result| tx.send(result).unwrap());
        let _ = device.poll(wgpu::Maintain::Wait);
        rx.recv().unwrap().unwrap();
        {
            let pixels = slice.get_mapped_range();
            let colors = Palette::new(prefs, mode == AppearanceMode::Dark);
            for expected in [colors.header, colors.accent] {
                assert!(pixels.chunks_exact(4).filter(|p| *p == expected.to_array()).count() > 100,
                    "Missing UI colors in {file}");
            }
            image::save_buffer_with_format(out.join(file), &pixels, width, height,
                image::ColorType::Rgba8, image::ImageFormat::Png).unwrap();
        }
        buffer.unmap();
    }
    let manifest = serde_json::json!({
        "version": env!("CARGO_PKG_VERSION"), "commit": std::env::var("GITHUB_SHA").unwrap(),
        "os": std::env::consts::OS, "renderer": "egui-wgpu offscreen, DX12",
        "adapter": adapter.get_info().name, "viewport_pixels": STORE,
        "source": "src/ui.rs App::paint", "sample_data": true,
        "files": screens.map(|(file, _, _)| file),
        "layout_checks": [{ "file": CREDITS, "viewport_pixels": COMPACT, "view": "Credits" }],
        "limits": "Windows test renders with sample data. These do not demonstrate live playback, detection, installation or Store certification."
    });
    std::fs::write(out.join("manifest.json"), serde_json::to_vec_pretty(&manifest).unwrap()).unwrap();
}
