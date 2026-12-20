use crate::system;
use crate::ui::{self, bad as red, good as green, muted};
use eframe::egui::{self, Color32, Margin, RichText, Sense, Stroke, Vec2};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq)]
enum StepState {
    Waiting,
    Working,
    Done,
    Failed,
}

#[derive(Clone)]
struct Step {
    title: String,
    detail: String,
    state: StepState,
}

#[derive(Default)]
struct Progress {
    steps: Vec<Step>,
    finished: Option<Instant>,
    error: Option<String>,
}

pub fn is_installed_copy() -> bool {
    let target = system::data_dir().join("PortTracker.exe");
    let here = std::env::current_exe().ok();
    match (here.and_then(|h| h.canonicalize().ok()), target.canonicalize().ok()) {
        (Some(a), Some(b)) => a == b,
        _ => false,
    }
}

pub fn run(app_running: bool) -> eframe::Result {
    let dir = system::data_dir();
    let target = dir.join("PortTracker.exe");
    let progress = Arc::new(Mutex::new(Progress {
        steps: vec![
            Step { title: "Copy Port Tracker".into(), detail: dir.to_string_lossy().into_owned(), state: StepState::Waiting },
            Step { title: "Add a Start menu entry".into(), detail: "Port Tracker".into(), state: StepState::Waiting },
            Step {
                title: if app_running { "Restart Port Tracker".into() } else { "Start Port Tracker".into() },
                detail: String::new(),
                state: StepState::Waiting,
            },
        ],
        ..Default::default()
    }));
    let p = progress.clone();
    thread::spawn(move || work(p, dir, target, app_running));
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Install Port Tracker")
            .with_inner_size([440.0, 330.0])
            .with_resizable(false)
            .with_icon(Arc::new(ui::icon(64))),
        ..Default::default()
    };
    eframe::run_native(
        "Install Port Tracker",
        options,
        Box::new(move |cc| {
            crate::theme::install(&cc.egui_ctx);
        ui::style(&cc.egui_ctx);
            Ok(Box::new(Installer { progress }))
        }),
    )
}

fn set(p: &Arc<Mutex<Progress>>, i: usize, state: StepState, detail: Option<String>) {
    let mut g = p.lock().unwrap();
    g.steps[i].state = state;
    if let Some(d) = detail {
        g.steps[i].detail = d;
    }
}

fn work(p: Arc<Mutex<Progress>>, dir: PathBuf, target: PathBuf, app_running: bool) {
    let pace = || thread::sleep(Duration::from_millis(550));
    pace();
    set(&p, 0, StepState::Working, None);
    let copied = (|| -> Result<(), String> {
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let me = std::env::current_exe().map_err(|e| e.to_string())?;
        if target.exists() {
            let new = target.with_extension("exe.new");
            std::fs::copy(&me, &new).map_err(|e| e.to_string())?;
            crate::update::swap_in(&target, &new)?;
        } else {
            std::fs::copy(&me, &target).map_err(|e| e.to_string())?;
        }
        Ok(())
    })();
    pace();
    if let Err(e) = copied {
        set(&p, 0, StepState::Failed, Some(e.clone()));
        p.lock().unwrap().error = Some(e);
        return;
    }
    set(&p, 0, StepState::Done, None);
    set(&p, 1, StepState::Working, None);
    let link = system::start_menu_link();
    let made = link.as_ref().map(|l| system::make_shortcut(l, &target)).unwrap_or(Err("no Start menu folder".into()));
    pace();
    match made {
        Ok(()) => set(&p, 1, StepState::Done, None),
        Err(e) => set(&p, 1, StepState::Failed, Some(e)),
    }
    set(&p, 2, StepState::Working, None);
    pace();
    let started = if app_running {
        std::fs::write(dir.join("relaunch.flag"), b"").map_err(|e| e.to_string())
    } else {
        std::process::Command::new(&target).spawn().map(|_| ()).map_err(|e| e.to_string())
    };
    match started {
        Ok(()) => set(&p, 2, StepState::Done, None),
        Err(e) => {
            set(&p, 2, StepState::Failed, Some(e.clone()));
            p.lock().unwrap().error = Some(e);
            return;
        }
    }
    p.lock().unwrap().finished = Some(Instant::now());
}

struct Installer {
    progress: Arc<Mutex<Progress>>,
}

impl eframe::App for Installer {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let (steps, finished, error) = {
            let g = self.progress.lock().unwrap();
            (g.steps.clone(), g.finished, g.error.clone())
        };
        if finished.is_some_and(|f| f.elapsed() > Duration::from_millis(1400)) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        egui::CentralPanel::default().frame(egui::Frame::new().fill(crate::theme::p().bg).inner_margin(Margin::same(22))).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui::orb(ui, finished.is_none() && error.is_none(), error.is_none());
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    let title = if error.is_some() {
                        "Install stopped"
                    } else if finished.is_some() {
                        "Port Tracker is installed"
                    } else {
                        "Installing Port Tracker"
                    };
                    ui.label(RichText::new(title).size(18.0).strong());
                    ui.label(RichText::new(format!("Version {}", crate::update::VERSION)).size(11.0).color(muted()));
                });
            });
            ui.add_space(14.0);
            let done = steps.iter().filter(|s| s.state == StepState::Done).count() as f32;
            let working = steps.iter().any(|s| s.state == StepState::Working) as u8 as f32 * 0.5;
            let target = (done + working) / steps.len() as f32;
            let shown = ctx.animate_value_with_time(egui::Id::new("install-bar"), target, 0.35);
            ui.add(egui::ProgressBar::new(shown).desired_height(6.0).fill(if error.is_some() { red() } else { green() }));
            ui.add_space(12.0);
            for s in &steps {
                ui.horizontal(|ui| {
                    mark(ui, s.state);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 1.0;
                        let color = if s.state == StepState::Waiting { muted() } else { crate::theme::p().fg };
                        ui.label(RichText::new(&s.title).size(14.0).color(color));
                        if !s.detail.is_empty() {
                            let dc = if s.state == StepState::Failed { red() } else { muted() };
                            ui.add(egui::Label::new(RichText::new(&s.detail).size(11.0).color(dc)).truncate());
                        }
                    });
                });
                ui.add_space(6.0);
            }
            if let Some(e) = &error {
                ui.add_space(4.0);
                ui.label(RichText::new(e).size(12.0).color(red()));
                if ui.button("Close").clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        });
        ctx.request_repaint_after(Duration::from_millis(30));
    }
}

fn mark(ui: &mut egui::Ui, state: StepState) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::hover());
    let p = ui.painter();
    let c = rect.center();
    match state {
        StepState::Waiting => {
            p.circle_stroke(c, 8.0, Stroke::new(1.5_f32, muted().gamma_multiply(0.6)));
        }
        StepState::Working => {
            let t = ui.input(|i| i.time) as f32 * 5.0;
            p.circle_stroke(c, 8.0, Stroke::new(1.5_f32, muted().gamma_multiply(0.3)));
            let pts: Vec<egui::Pos2> = (0..=16).map(|k| c + Vec2::angled(t + k as f32 * 0.12) * 8.0).collect();
            p.add(egui::Shape::line(pts, Stroke::new(2.0_f32, green())));
        }
        StepState::Done => {
            p.circle_filled(c, 9.0, green());
            let ink = Color32::from_rgb(14, 40, 28);
            p.line_segment([c + Vec2::new(-4.0, 0.5), c + Vec2::new(-1.0, 3.5)], Stroke::new(2.0_f32, ink));
            p.line_segment([c + Vec2::new(-1.0, 3.5), c + Vec2::new(4.5, -3.0)], Stroke::new(2.0_f32, ink));
        }
        StepState::Failed => {
            p.circle_filled(c, 9.0, red());
            let ink = Color32::from_rgb(50, 12, 12);
            p.line_segment([c + Vec2::new(-3.5, -3.5), c + Vec2::new(3.5, 3.5)], Stroke::new(2.0_f32, ink));
            p.line_segment([c + Vec2::new(3.5, -3.5), c + Vec2::new(-3.5, 3.5)], Stroke::new(2.0_f32, ink));
        }
    }
}
