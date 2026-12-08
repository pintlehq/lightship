//! Frozen log history and explicit, atomic file export.
use super::*;
use std::{collections::VecDeque, io::Write, path::PathBuf};
#[derive(Clone)]
pub struct Page {
    pub text: String,
    pub capped: bool,
}
impl Session {
    pub(super) async fn log_reader(
        &self,
        pod: &Value,
        options: &LogOptions,
        follow: bool,
        tail: Option<usize>,
    ) -> Result<impl futures::AsyncBufRead + Unpin + use<>, String> {
        let item = builtin("pods").item(pod);
        let current = self.json(&item).await?;
        details::same_uid(pod, &current)?;
        let mut path = format!(
            "{item}/log?container={}&previous={}&timestamps={}&follow={follow}",
            encode(&options.container),
            options.previous,
            options.timestamps
        );
        if let Some(lines) = tail {
            path.push_str(&format!("&tailLines={lines}"));
        }
        self.client.request_stream(get(&path)).await.map_err(error)
    }
}
impl Session {
    async fn read_log_page(
        &self,
        pod: &Value,
        options: &LogOptions,
        lines: usize,
        limit: usize,
    ) -> Result<Page, String> {
        let mut stream = self.log_reader(pod, options, false, Some(lines)).await?;
        let mut bytes = VecDeque::new();
        let mut chunk = [0; 8192];
        let mut capped = false;
        loop {
            let n = stream
                .read(&mut chunk)
                .await
                .map_err(|_| "History interrupted")?;
            if n == 0 {
                break;
            }
            bytes.extend(&chunk[..n]);
            if bytes.len() > limit {
                bytes.drain(..bytes.len() - limit);
                capped = true;
            }
        }
        let bytes = bytes.make_contiguous();
        let start = if capped {
            bytes
                .iter()
                .position(|&b| b == b'\n')
                .map_or(bytes.len(), |i| i + 1)
        } else {
            0
        };
        Ok(Page {
            text: String::from_utf8_lossy(&bytes[start..]).into_owned(),
            capped,
        })
    }

    async fn write_logs(
        &self,
        sources: Vec<(Value, LogOptions)>,
        path: PathBuf,
    ) -> Result<(), String> {
        if sources.is_empty() || sources.len() > 16 {
            return Err("Select between 1 and 16 Pods".into());
        }
        let directory = path.parent().ok_or("Invalid destination")?;
        let mut file =
            tempfile::NamedTempFile::new_in(directory).map_err(|_| "Cannot create log file")?;
        let mut chunk = [0; 65536];
        for (i, (pod, options)) in sources.iter().enumerate() {
            let mut reader = self.log_reader(pod, options, false, None).await?;
            if sources.len() > 1 {
                let meta = &pod["metadata"];
                writeln!(
                    file,
                    "{}=== {}/{}/{} ===",
                    if i == 0 { "" } else { "\n" },
                    meta["namespace"].as_str().unwrap_or(""),
                    meta["name"].as_str().unwrap_or(""),
                    options.container
                )
                .map_err(|_| "Cannot write log file")?;
            }
            loop {
                let n = reader
                    .read(&mut chunk)
                    .await
                    .map_err(|_| "Log download interrupted")?;
                if n == 0 {
                    break;
                }
                file.write_all(&chunk[..n])
                    .map_err(|_| "Cannot write log file")?;
                tokio::task::yield_now().await;
            }
        }
        file.flush().map_err(|_| "Cannot flush log file")?;
        file.persist(path).map_err(|_| "Cannot save log file")?;
        Ok(())
    }
}
impl Backend {
    pub fn log_page(
        &self,
        id: &str,
        pod: Value,
        options: LogOptions,
        lines: usize,
        limit: usize,
    ) -> Job<Page> {
        let session = self.session(id);
        self.job(async move {
            let session = session?;
            let mut cancel = session.cancelled.subscribe();
            tokio::select! {
                biased;
                _ = cancel.changed() => Err("Disconnected".into()),
                result = session.read_log_page(&pod,&options,lines,limit) => result,
            }
        })
    }
    pub fn export_logs(
        &self,
        id: &str,
        sources: Vec<(Value, LogOptions)>,
        path: PathBuf,
    ) -> Job<()> {
        let session = self.session(id);
        self.job(async move {
            let session = session?;
            let mut cancel = session.cancelled.subscribe();
            tokio::select! {
                biased;
                _ = cancel.changed() => Err("Disconnected · download cancelled".into()),
                result = session.write_logs(sources,path) => result,
            }
        })
    }
}
