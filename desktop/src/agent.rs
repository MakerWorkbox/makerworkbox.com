//! An explicitly launched stdio session can edit only its initial scratch project.
use crate::{Tab, bin::Bin, cuts, project::History};
use base64::Engine as _;
use eframe::egui;
use rmcp::{
    ServerHandler, ServiceExt,
    handler::server::wrapper::Parameters,
    model::{CallToolResult, ContentBlock},
    schemars::{self, JsonSchema},
    tool, tool_handler, tool_router,
};
use serde::Deserialize;
use serde_json::json;
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Duration,
};
use tokio::sync::oneshot;

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Edit {
    revision: u64,
    bin: Bin,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Version {
    revision: u64,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct CutEdit {
    revision: u64,
    job: cuts::Job,
    #[serde(default)]
    choice: usize,
}
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct CutView {
    revision: u64,
    page: usize,
    step: Option<usize>,
}

enum Action {
    CutEdit(Box<CutEdit>),
    CutView(CutView),
    Read,
    Edit(Edit),
    Undo(u64),
    Capture(u64),
}
enum Answer {
    State(String),
    Image(egui::ColorImage),
}
type Reply = Result<Answer, String>;
type Request = (Action, oneshot::Sender<Reply>);

#[derive(Clone)]
struct Server {
    router: rmcp::handler::server::router::tool::ToolRouter<Self>,
    ctx: egui::Context,
    send: mpsc::SyncSender<Request>,
    active: Arc<AtomicBool>,
}

fn failure(message: impl Into<String>) -> CallToolResult {
    CallToolResult::error(vec![ContentBlock::text(message.into())])
}

fn encode(image: egui::ColorImage) -> Result<ContentBlock, png::EncodingError> {
    let mut data = Vec::new();
    let mut encoder = png::Encoder::new(&mut data, image.width() as u32, image.height() as u32);
    encoder.set_color(png::ColorType::Rgba);
    let pixels: Vec<_> = image.pixels.iter().flat_map(|p| p.to_array()).collect();
    encoder.write_header()?.write_image_data(&pixels)?;
    Ok(ContentBlock::image(
        base64::engine::general_purpose::STANDARD.encode(data),
        "image/png",
    ))
}

impl Server {
    async fn call(&self, action: Action) -> CallToolResult {
        if !self.active.load(Ordering::Acquire) {
            return failure("Project disconnected.");
        }
        let (tx, rx) = oneshot::channel();
        if self.send.try_send((action, tx)).is_err() {
            return failure("The workbench is busy or closed.");
        }
        self.ctx.request_repaint();
        let result = tokio::time::timeout(Duration::from_secs(8), rx).await;
        if !self.active.load(Ordering::Acquire) {
            return failure("Project disconnected.");
        }
        match result {
            Ok(Ok(Ok(Answer::State(text)))) => {
                CallToolResult::success(vec![ContentBlock::text(text)])
            }
            Ok(Ok(Ok(Answer::Image(image)))) => match encode(image) {
                Ok(block) => CallToolResult::success(vec![block]),
                Err(e) => failure(e.to_string()),
            },
            Ok(Ok(Err(e))) => failure(e),
            _ => failure("No reply. Read the current revision before retrying."),
        }
    }
}

#[tool_router]
impl Server {
    /// Inspect the visible bin, revision and preview readiness.
    #[tool(annotations(read_only_hint = true))]
    async fn inspect_bin(&self) -> CallToolResult {
        self.call(Action::Read).await
    }

    /// Replace bin settings in one undoable edit. Width and depth are cells (1–7), height is U (1–20).
    #[tool(annotations(destructive_hint = false, open_world_hint = false))]
    async fn edit_bin(&self, Parameters(edit): Parameters<Edit>) -> CallToolResult {
        self.call(Action::Edit(edit)).await
    }

    /// Inspect the cutting job, alternatives and selected plan. Dimensions in mm, waste in mm² for sheets or mm for bars. Coordinates start at the untrimmed lower left. All indexes start at zero.
    #[tool(annotations(read_only_hint = true))]
    async fn inspect_cuts(&self) -> CallToolResult {
        self.call(Action::Read).await
    }

    /// Replace the complete cutting job and optionally select a zero-based alternative. Undoable.
    #[tool(annotations(destructive_hint = false, open_world_hint = false))]
    async fn edit_cuts(&self, Parameters(e): Parameters<CutEdit>) -> CallToolResult {
        self.call(Action::CutEdit(Box::new(e))).await
    }

    /// Show a stock page and optionally highlight a cut step. Both indexes start at zero.
    #[tool(annotations(destructive_hint = false, open_world_hint = false))]
    async fn view_cut(&self, Parameters(v): Parameters<CutView>) -> CallToolResult {
        self.call(Action::CutView(v)).await
    }

    /// Undo the latest design edit, including a manual edit.
    #[tool(annotations(destructive_hint = true, open_world_hint = false))]
    async fn undo(&self, Parameters(v): Parameters<Version>) -> CallToolResult {
        self.call(Action::Undo(v.revision)).await
    }

    /// Capture the visible workbench after inspection reports ready.
    #[tool(annotations(read_only_hint = true))]
    async fn screenshot(&self, Parameters(v): Parameters<Version>) -> CallToolResult {
        self.call(Action::Capture(v.revision)).await
    }
}

#[tool_handler(router=self.router,
    name = "makerworkbox-desktop",
    instructions = "Inspect the project before editing. Only the visible scratch project is accessible. Wait for ready before requesting a screenshot."
)]
impl ServerHandler for Server {}

#[derive(Clone, Copy, PartialEq)]
struct Frame {
    revision: u64,
    area: egui::Rect,
    scale: f32,
    view: Option<(usize, Option<usize>, bool)>,
}
pub struct Session {
    scope: Tab,
    active: Arc<AtomicBool>,
    requests: mpsc::Receiver<Request>,
    frame: Arc<std::sync::Mutex<Option<Frame>>>,
    last_edit: Option<u64>,
}

impl Session {
    pub fn permits(&self, tab: Tab) -> bool {
        self.scope == tab
    }
    pub fn start(ctx: egui::Context, scope: Tab) -> Self {
        let (send, requests) = mpsc::sync_channel(8);
        let active = Arc::new(AtomicBool::new(true));
        let mut router = Server::tool_router();
        let excluded: &[&str] = if scope == Tab::Cuts {
            &["inspect_bin", "edit_bin"]
        } else {
            &["inspect_cuts", "edit_cuts", "view_cut"]
        };
        for name in excluded {
            router.remove_route(name);
        }
        let server = Server {
            router,
            ctx: ctx.clone(),
            send,
            active: active.clone(),
        };
        let live = active.clone();
        std::thread::spawn(move || {
            if let Err(e) = serve(server) {
                eprintln!("MCP stopped. {e}");
            }
            live.store(false, Ordering::Release);
            ctx.request_repaint();
        });
        Self {
            scope,
            active,
            requests,
            frame: Default::default(),
            last_edit: None,
        }
    }
    pub fn disconnect(&self) {
        self.active.store(false, Ordering::Release);
    }

    pub fn controls(&self, ui: &mut egui::Ui, revision: u64) {
        if self.active.load(Ordering::Acquire) {
            ui.separator();
            if ui.button("Disconnect MCP").clicked() {
                self.disconnect();
            }
            if self.last_edit == Some(revision) {
                ui.label("Agent edit");
            }
        } else {
            ui.label("MCP off");
        }
    }

    pub fn pause_for_dialog(&mut self, ctx: &egui::Context) {
        *self.frame.lock().unwrap() = None;
        if let Ok((_, tx)) = self.requests.try_recv() {
            let _ = tx.send(Err("Close the printer dialog before using MCP.".into()));
            ctx.request_repaint();
        }
    }

    pub fn dispatch(
        &mut self,
        ctx: &egui::Context,
        history: &mut History,
        ready: bool,
        area: egui::Rect,
        mut cutter: Option<&mut cuts::Workbench>,
    ) {
        let scale = ctx.pixels_per_point();
        if (self.scope == Tab::Cuts) != cutter.is_some() {
            self.disconnect();
            return;
        }
        let view = cutter.as_deref().map(cuts::Workbench::view);
        let current = ready.then_some(Frame {
            revision: history.revision(),
            area,
            scale,
            view,
        });
        *self.frame.lock().unwrap() = current;
        if !self.active.load(Ordering::Acquire) {
            return;
        }
        let Ok((action, tx)) = self.requests.try_recv() else {
            return;
        };
        ctx.request_repaint();
        if tx.is_closed() {
            return;
        }
        let before = history.revision();
        let result = match action {
            Action::Read => Ok(()),
            Action::CutEdit(e) if e.revision == before && cutter.is_some() => {
                e.job.check_agent_limits().and_then(|_| {
                    history.set_cuts(cuts::Design {
                        job: e.job,
                        choice: e.choice,
                    })
                })
            }
            Action::CutView(v) if v.revision == before && cutter.is_some() => {
                cutter.as_deref_mut().unwrap().select_cut(v.page, v.step)
            }
            Action::CutEdit(_) | Action::CutView(_) => {
                Err("Refresh the cutting plan before making changes.".into())
            }
            Action::Edit(edit) => history.edit(edit.revision, edit.bin),
            Action::Undo(id) if id == before && history.can_undo() => {
                history.undo();
                Ok(())
            }
            Action::Undo(_) => Err("Revision changed or no edit to undo.".into()),
            Action::Capture(id) if id == before && ready => {
                let live = self.active.clone();
                let frame = self.frame.clone();
                ctx.request_screenshot(move |image| {
                    let rect = area * scale;
                    if !live.load(Ordering::Acquire)
                        || *frame.lock().unwrap() != current
                        || !rect.is_positive()
                        || rect.min.x < 0.
                        || rect.min.y < 0.
                        || rect.max.x > image.width() as f32
                        || rect.max.y > image.height() as f32
                    {
                        let _ = tx.send(Err("The view changed. Refresh before capturing.".into()));
                    } else {
                        let _ = tx.send(Ok(Answer::Image(image.region(&rect, None))));
                    }
                });
                return;
            }
            Action::Capture(_) => Err("The requested revision is not ready.".into()),
        };
        let revision = history.revision();
        if revision != before {
            self.last_edit = Some(revision);
            *self.frame.lock().unwrap() = None;
        }
        let changed = view != cutter.as_deref().map(cuts::Workbench::view);
        if changed {
            *self.frame.lock().unwrap() = None;
        }
        let mut state = json!({
            "revision":revision,

            "ready":ready && revision==before && !changed,
            "dirty":history.dirty()
        });
        let _ = tx.send(result.and_then(|_| {
            if let Some(c) = cutter {
                state["cuts"] =
                    c.snapshot(history.project().cuts.as_ref().ok_or("No cutting plan.")?);
            } else {
                state["bin"] = json!(history.bin());
            }
            Ok(Answer::State(state.to_string()))
        }));
    }
}

fn serve(server: Server) -> Result<(), Box<dyn std::error::Error>> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()?;
    let result = runtime.block_on(async {
        server
            .serve(rmcp::transport::stdio())
            .await?
            .waiting()
            .await?;
        Ok(())
    });
    runtime.shutdown_background();
    result
}
