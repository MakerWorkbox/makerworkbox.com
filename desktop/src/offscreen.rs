//! GPU evidence from the same application frame loop without a native window.
use super::*;
use egui_kittest::{Harness, wgpu::WgpuTestRenderer};
#[test]
#[ignore = "Explicit GPU capture pass"]
fn review_workspaces() {
    super::main().unwrap();
}

pub(super) fn capture(
    create: impl FnOnce(
        &eframe::CreationContext<'_>,
    ) -> Result<Desktop, Box<dyn std::error::Error + Send + Sync>>,
) {
    let root = PathBuf::from("target/ux-review");
    std::fs::create_dir_all(&root).unwrap();
    let gpu = egui_kittest::wgpu::create_render_state(
        egui_kittest::wgpu::default_wgpu_setup(),
        eframe::egui_wgpu::RendererOptions {
            depth_stencil_format: Some(eframe::wgpu::TextureFormat::Depth32Float),
            ..eframe::egui_wgpu::RendererOptions::PREDICTABLE
        },
    );
    let mut h = Harness::builder()
        .with_size(egui::vec2(1280., 900.))
        .with_accessibility_check(false)
        .renderer(WgpuTestRenderer::from_render_state(gpu.clone()))
        .build_eframe(|cc| create(cc).unwrap());
    use egui_kittest::kittest::Queryable;
    let work = tempfile::tempdir().unwrap();
    let example = work.path().join("Example.mwb");
    project::save(&example, &project::Project::default()).unwrap();
    h.state_mut().files.pending = Some(Action::Path(example.clone()));
    h.run_steps(3);
    assert_eq!(h.state().title, "Example");
    let mut b = h.state().history.bin();
    b.width = 4;
    let id = h.state().history.revision();
    h.state_mut().history.edit(id, b).unwrap();
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    h.run_steps(2);
    assert!(!h.state().history.dirty());
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Y);
    h.run_steps(2);
    assert!(h.state().history.dirty());
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::S);
    h.run_steps(2);
    assert!(!h.state().history.dirty());
    assert_eq!(project::open(&example).unwrap().bin.width, 4);
    h.state_mut().files.pending = Some(Action::New);
    h.run_steps(3);
    for (i, tab) in [
        Tab::Home,
        Tab::Bins,
        Tab::Layout,
        Tab::Cuts,
        Tab::Cases,
        Tab::Labels,
        Tab::Baseplates,
        Tab::Queue,
        Tab::Scad,
    ]
    .into_iter()
    .enumerate()
    {
        shell::navigate(&h.ctx, tab);
        for _ in 0..40 {
            h.step();
            if h.state().tab == tab && (tab != Tab::Bins || h.state().solid.is_some()) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(75));
        }
        assert_eq!(h.state().tab, tab);
        if tab == Tab::Bins {
            assert!(h.state().solid.is_some(), "{:?}", h.state().error);
        }
        h.run_steps(5);
        frame(&gpu, &h.ctx, h.output())
            .save(root.join(format!("{i}.png")))
            .unwrap();
        if tab == Tab::Bins {
            h.get_by_label("Cutaway").click();
            h.run_steps(5);
            frame(&gpu, &h.ctx, h.output())
                .save(root.join("cutaway.png"))
                .unwrap();
            h.get_by_label("Cutaway").click();
            h.run_steps(2);
            h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::K);
            h.run_steps(4);
            h.get_by_label("Find tools and settings");
            frame(&gpu, &h.ctx, h.output())
                .save(root.join("find.png"))
                .unwrap();
            h.input_mut()
                .events
                .push(egui::Event::Text("puzzle".into()));
            h.run_steps(2);
            h.key_press(egui::Key::Enter);
            h.run_steps(4);
            assert_eq!(h.state().tab, Tab::Baseplates);
        }
    }
    if let Ok(name) = std::env::var("MWB_TEST_MODEL") {
        shell::navigate(&h.ctx, Tab::Gallery);
        h.run_steps(6);
        frame(&gpu, &h.ctx, h.output())
            .save(root.join("models.png"))
            .unwrap();
        h.get_by_role_and_label(egui::accesskit::Role::Button, name.as_str())
            .click();
        h.run_steps(4);
        assert_eq!(h.state().tab, Tab::Document);
        for _ in 0..120 {
            h.step();
            if h.state()
                .custom
                .as_ref()
                .is_some_and(customizer::Design::ready)
            {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(75));
        }
        assert!(
            h.state()
                .custom
                .as_ref()
                .is_some_and(customizer::Design::ready)
        );
        h.run_steps(4);
        frame(&gpu, &h.ctx, h.output())
            .save(root.join("local-model.png"))
            .unwrap();
        shell::navigate(&h.ctx, Tab::Scad);
        h.run_steps(6);
    }
    h.set_size(egui::vec2(780., 560.));
    h.run_steps(6);
    frame(&gpu, &h.ctx, h.output())
        .save(root.join("compact.png"))
        .unwrap();
    h.state_mut().editor.show_libraries();
    h.run_steps(6);
    frame(&gpu, &h.ctx, h.output())
        .save(root.join("libraries.png"))
        .unwrap();
}

// The default test pass lacks the Depth32Float attachment used by the CAD callbacks.
fn frame(
    gpu: &eframe::egui_wgpu::RenderState,
    ctx: &egui::Context,
    output: &egui::FullOutput,
) -> image::RgbaImage {
    use eframe::wgpu::*;
    let device = &gpu.device;
    let ppp = ctx.pixels_per_point();
    let size = ctx.content_rect().size() * ppp;
    let [width, height] = [size.x, size.y].map(|n| n.round() as u32);
    let screen = eframe::egui_wgpu::ScreenDescriptor {
        pixels_per_point: ppp,
        size_in_pixels: [width, height],
    };
    let size = Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };
    let make = |format, usage| {
        device.create_texture(&TextureDescriptor {
            label: None,
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format,
            usage,
            view_formats: &[],
        })
    };
    let target = make(
        gpu.target_format,
        TextureUsages::COPY_SRC | TextureUsages::RENDER_ATTACHMENT,
    );
    let color = target.create_view(&Default::default());
    let depth = make(
        TextureFormat::Depth32Float,
        TextureUsages::RENDER_ATTACHMENT,
    )
    .create_view(&Default::default());
    let shapes = ctx.tessellate(output.shapes.clone(), ppp);
    let mut encoder = device.create_command_encoder(&Default::default());
    let mut renderer = gpu.renderer.write();
    let mut commands = renderer.update_buffers(device, &gpu.queue, &mut encoder, &shapes, &screen);
    {
        let mut pass = encoder
            .begin_render_pass(&RenderPassDescriptor {
                color_attachments: &[Some(RenderPassColorAttachment {
                    view: &color,
                    resolve_target: None,
                    depth_slice: None,
                    ops: Operations {
                        load: LoadOp::Clear(Color::BLACK),
                        store: StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                    view: &depth,
                    depth_ops: Some(Operations {
                        load: LoadOp::Clear(1.),
                        store: StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            })
            .forget_lifetime();
        renderer.render(&mut pass, &shapes, &screen);
    }
    let stride = (width * 4).next_multiple_of(COPY_BYTES_PER_ROW_ALIGNMENT);
    let buffer = device.create_buffer(&BufferDescriptor {
        label: None,
        size: u64::from(height) * u64::from(stride),
        usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    encoder.copy_texture_to_buffer(
        target.as_image_copy(),
        TexelCopyBufferInfo {
            buffer: &buffer,
            layout: TexelCopyBufferLayout {
                bytes_per_row: Some(stride),
                ..Default::default()
            },
        },
        size,
    );
    commands.push(encoder.finish());
    let id = gpu.queue.submit(commands);
    let slice = buffer.slice(..);
    let (send, recv) = std::sync::mpsc::channel();
    slice.map_async(MapMode::Read, move |r| {
        let _ = send.send(r);
    });
    let timeout = std::time::Duration::from_secs(10);
    device
        .poll(PollType::Wait {
            submission_index: Some(id),
            timeout: Some(timeout),
        })
        .unwrap();
    recv.recv_timeout(timeout).unwrap().unwrap();
    let mut pixels: Vec<u8> = slice
        .get_mapped_range()
        .unwrap()
        .chunks_exact(stride as usize)
        .flat_map(|row| row[..width as usize * 4].iter().copied())
        .collect();
    if matches!(
        gpu.target_format,
        TextureFormat::Bgra8Unorm | TextureFormat::Bgra8UnormSrgb
    ) {
        for p in pixels.as_chunks_mut::<4>().0 {
            p.swap(0, 2);
        }
    }
    image::RgbaImage::from_raw(width, height, pixels).unwrap()
}
