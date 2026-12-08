//! Shared controls for the detail and combined log viewers.
use super::*;
use backend::{Backend, Job, LogOptions, log_io::Page};
use gpui::ScrollHandle;
use gpui::component::Disableable;
use serde_json::Value;
use std::{sync::Arc, time::Duration};

pub type Sources = Vec<(Value, LogOptions)>;
pub struct Download {
    job: Option<Job<()>>,
    message: String,
    choosing: bool,
}
impl Download {
    pub fn new(cx: &mut App) -> Entity<Self> {
        cx.new(|_| Self {
            job: None,
            message: String::new(),
            choosing: false,
        })
    }
    pub fn controls(
        owner: &Entity<Self>,
        backend: Arc<Backend>,
        cluster: String,
        sources: Sources,
        cx: &App,
    ) -> gpui::AnyElement {
        let state = owner.read(cx);
        let active = state.job.is_some();
        let busy = active || state.choosing;
        let message = state.message.clone();
        let owner = owner.downgrade();
        div()
            .flex()
            .gap_2()
            .items_center()
            .child(
                Button::new("export-full-logs")
                    .small()
                    .label(if active {
                        "Cancel download"
                    } else {
                        "Download logs"
                    })
                    .disabled(!active && (sources.is_empty() || state.choosing))
                    .on_click(move |_, _, cx| {
                        let _ = owner.update(cx, |this, cx| {
                            if active {
                                this.job = None;
                                this.message = "Download cancelled".into();
                                cx.notify();
                            } else if !busy && !this.choosing && this.job.is_none() {
                                let path = cx.prompt_for_new_path(
                                    &std::env::temp_dir(),
                                    Some("lightship.log"),
                                );
                                this.choosing = true;
                                let backend = backend.clone();
                                let cluster = cluster.clone();
                                let sources = sources.clone();
                                cx.spawn(async move |owner, cx| {
                                    let path = path.await;
                                    let _ = owner.update(cx, |this, cx| {
                                        this.choosing = false;
                                        if let Ok(Ok(Some(path))) = path {
                                            this.message = "Downloading…".into();
                                            this.job =
                                                Some(backend.export_logs(&cluster, sources, path));
                                        }
                                        cx.notify();
                                    });
                                    loop {
                                        cx.background_executor()
                                            .timer(Duration::from_millis(100))
                                            .await;
                                        if !owner
                                            .update(cx, |this, cx| {
                                                if let Some(result) =
                                                    this.job.as_mut().and_then(Job::take)
                                                {
                                                    this.job = None;
                                                    this.message = result
                                                        .map(|_| "Saved log file".to_string())
                                                        .unwrap_or_else(|e| e);
                                                    cx.notify();
                                                }
                                                this.job.is_some()
                                            })
                                            .unwrap_or(false)
                                        {
                                            break;
                                        }
                                    }
                                })
                                .detach();
                                cx.notify();
                            }
                        });
                    }),
            )
            .child(message)
            .into_any_element()
    }
}
#[derive(Default)]
pub struct History {
    lines: usize,
    job: Option<Job<Page>>,
    done: bool,
    pub status: String,
}
impl History {
    pub fn available(&self, text: &str) -> bool {
        !text.is_empty() && !self.done && self.job.is_none()
    }
    pub fn cancel(&mut self) {
        if self.job.take().is_some() {
            self.status.clear();
        }
    }
    pub fn start(
        &mut self,
        backend: &Backend,
        cluster: &str,
        source: (Value, LogOptions),
        limit: usize,
    ) {
        self.lines = (self.lines.max(1000) * 2).min(32000);
        self.job = Some(backend.log_page(cluster, source.0, source.1, self.lines, limit));
        self.status = "Loading older lines…".into();
    }
    pub fn poll(&mut self, text: &mut String) -> bool {
        let Some(result) = self.job.as_mut().and_then(Job::take) else {
            return false;
        };
        self.job = None;
        match result {
            Err(e) => self.status = e,
            Ok(page) => {
                self.done =
                    page.capped || self.lines >= 32000 || page.text.lines().count() < self.lines;
                self.status = if page.capped || self.lines >= 32000 {
                    "History display limit reached"
                } else if self.done {
                    "Start of available logs"
                } else {
                    "Scroll up for older lines"
                }
                .into();
                if let Some(prefix) = older_prefix(&page.text, text) {
                    text.insert_str(0, prefix);
                } else {
                    self.status = if self.done {
                        "Earlier lines unavailable · log overlap lost"
                    } else {
                        "No overlap · load a larger history window"
                    }
                    .into();
                }
            }
        }
        true
    }
}
// Keep all occurrences, including consecutive identical messages. Only prepend bytes
// before the contiguous retained snapshot, never append lines received after pausing.
fn older_prefix<'a>(page: &'a str, current: &str) -> Option<&'a str> {
    page.rfind(current).map(|offset| &page[..offset])
}
pub fn at_bottom(scroll: &ScrollHandle) -> bool {
    scroll.max_offset().y + scroll.offset().y <= px(1.)
}
pub fn near_top(scroll: &ScrollHandle, event: &gpui::ScrollEvent) -> bool {
    let delta = event.delta.pixel_delta(px(16.)).y;
    delta > px(0.) && scroll.offset().y + delta >= px(-1.)
}
pub fn restore_anchor(scroll: &ScrollHandle, old: &mut Option<gpui::Pixels>) -> bool {
    if let Some(before) = old.take() {
        let gain = (scroll.max_offset().y - before).max(px(0.));
        let mut offset = scroll.offset();
        offset.y -= gain;
        scroll.set_offset(offset);
        return gain > px(0.);
    }
    false
}

#[cfg(test)]
mod tests {
    use super::older_prefix;
    #[test]
    fn prepend_keeps_duplicate_lines_and_rejects_rotated_logs() {
        let current = "t2 repeated\nt2 repeated\nt3 partial";
        let page = format!("t1 first\n{current} line\nt4 new\n");
        assert_eq!(older_prefix(&page, current), Some("t1 first\n"));
        assert_eq!(older_prefix("t4 rotated\nt5 latest\n", current), None);
    }
}
