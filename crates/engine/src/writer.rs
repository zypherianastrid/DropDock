use std::fs::{File, OpenOptions};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use bytes::Bytes;
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinHandle;

use crate::error::EngineError;
use crate::filename::to_windows_long_path;

enum WriterCommand {
    Write {
        offset: u64,
        data: Bytes,
        ack: Option<oneshot::Sender<Result<(), EngineError>>>,
    },
    Flush(oneshot::Sender<Result<(), EngineError>>),
    Close(oneshot::Sender<Result<(), EngineError>>),
}

/// Pre-allocating positional file writer with bounded backpressure queue.
#[derive(Clone)]
pub struct PositionalWriter {
    tx: mpsc::Sender<WriterCommand>,
}

/// Guard handle that finishes the writer thread gracefully when dropped or finalized.
pub struct WriterHandle {
    pub writer: PositionalWriter,
    task: Option<JoinHandle<()>>,
}

fn is_disk_full_error(err: &std::io::Error) -> bool {
    if err.kind() == ErrorKind::StorageFull {
        return true;
    }
    #[cfg(windows)]
    {
        if matches!(err.raw_os_error(), Some(112) | Some(39)) {
            return true;
        }
    }
    false
}

#[cfg(windows)]
fn enable_sparse_file(file: &File) {
    use std::os::windows::io::AsRawHandle;
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::IO::DeviceIoControl;
    use windows::Win32::System::Ioctl::FSCTL_SET_SPARSE;

    let mut bytes_returned: u32 = 0;
    let handle = HANDLE(file.as_raw_handle());
    // Sparse allocation prevents NTFS from synchronously zero-filling gigabytes on high-offset segment writes.
    unsafe {
        let _ = DeviceIoControl(
            handle,
            FSCTL_SET_SPARSE,
            None,
            0,
            None,
            0,
            Some(&mut bytes_returned),
            None,
        );
    }
}

fn map_write_error(err: std::io::Error) -> EngineError {
    if is_disk_full_error(&err) {
        EngineError::Io(format!("disk full while writing download data: {err}"))
    } else {
        EngineError::Io(format!("failed writing download data: {err}"))
    }
}

fn write_all_at(file: &File, offset: u64, mut data: &[u8]) -> std::io::Result<()> {
    let mut cursor = offset;
    while !data.is_empty() {
        #[cfg(windows)]
        let written = std::os::windows::fs::FileExt::seek_write(file, data, cursor)?;
        #[cfg(not(windows))]
        let written = std::os::unix::fs::FileExt::write_at(file, data, cursor)?;

        if written == 0 {
            return Err(std::io::Error::new(
                ErrorKind::WriteZero,
                "failed to write whole buffer",
            ));
        }
        cursor += written as u64;
        data = &data[written..];
    }
    Ok(())
}

impl WriterHandle {
    /// Opens or creates the `.part` file, pre-allocating `total_bytes` without truncating existing partial progress.
    pub async fn open(part_path: &Path, total_bytes: Option<u64>) -> Result<Self, EngineError> {
        let resolved: PathBuf = to_windows_long_path(part_path);
        if let Some(parent) = resolved.parent() {
            tokio::fs::create_dir_all(parent)
                .await
                .map_err(|err| EngineError::Io(format!("failed creating download dir: {err}")))?;
        }

        let file = tokio::task::spawn_blocking(move || -> Result<File, EngineError> {
            let file = OpenOptions::new()
                .read(true)
                .write(true)
                .create(true)
                .truncate(false)
                .open(&resolved)
                .map_err(map_write_error)?;

            if let Some(total) = total_bytes {
                let current_len = file.metadata().map_err(map_write_error)?.len();
                if current_len < total {
                    #[cfg(windows)]
                    if total > 4 * 1024 * 1024 {
                        enable_sparse_file(&file);
                    }
                    file.set_len(total).map_err(map_write_error)?;
                }
            }
            Ok(file)
        })
        .await
        .map_err(|err| EngineError::Io(format!("writer init task failed: {err}")))??;

        // Bounded queue provides backpressure so slow disks throttle network streams cleanly.
        let (tx, mut rx) = mpsc::channel::<WriterCommand>(128);
        let task = tokio::task::spawn_blocking(move || {
            let mut fatal_error: Option<String> = None;
            while let Some(cmd) = rx.blocking_recv() {
                match cmd {
                    WriterCommand::Write { offset, data, ack } => {
                        let res = if let Some(ref existing_err) = fatal_error {
                            Err(EngineError::Io(existing_err.clone()))
                        } else {
                            write_all_at(&file, offset, &data).map_err(|err| {
                                let mapped = map_write_error(err);
                                fatal_error = Some(mapped.to_string());
                                mapped
                            })
                        };
                        if let Some(reply) = ack {
                            let _ = reply.send(res);
                        }
                    }
                    WriterCommand::Flush(ack) => {
                        let res = if let Some(ref existing_err) = fatal_error {
                            Err(EngineError::Io(existing_err.clone()))
                        } else {
                            file.sync_data().map_err(map_write_error)
                        };
                        let _ = ack.send(res);
                    }
                    WriterCommand::Close(ack) => {
                        let res = if let Some(ref existing_err) = fatal_error {
                            Err(EngineError::Io(existing_err.clone()))
                        } else {
                            file.sync_all().map_err(map_write_error)
                        };
                        let _ = ack.send(res);
                        break;
                    }
                }
            }
        });

        Ok(Self {
            writer: PositionalWriter { tx },
            task: Some(task),
        })
    }

    pub async fn finish(mut self) -> Result<(), EngineError> {
        self.writer.close().await?;
        if let Some(handle) = self.task.take() {
            let _ = handle.await;
        }
        Ok(())
    }
}

impl PositionalWriter {
    pub async fn write_at(&self, offset: u64, data: Bytes) -> Result<(), EngineError> {
        let (ack_tx, ack_rx) = oneshot::channel();
        self.tx
            .send(WriterCommand::Write {
                offset,
                data,
                ack: Some(ack_tx),
            })
            .await
            .map_err(|_| EngineError::Io("writer channel closed".to_owned()))?;
        ack_rx
            .await
            .map_err(|_| EngineError::Io("writer dropped response".to_owned()))?
    }

    pub async fn flush(&self) -> Result<(), EngineError> {
        let (ack_tx, ack_rx) = oneshot::channel();
        self.tx
            .send(WriterCommand::Flush(ack_tx))
            .await
            .map_err(|_| EngineError::Io("writer channel closed".to_owned()))?;
        ack_rx
            .await
            .map_err(|_| EngineError::Io("writer dropped flush response".to_owned()))?
    }

    async fn close(&self) -> Result<(), EngineError> {
        let (ack_tx, ack_rx) = oneshot::channel();
        if self.tx.send(WriterCommand::Close(ack_tx)).await.is_ok() {
            return ack_rx
                .await
                .map_err(|_| EngineError::Io("writer dropped close response".to_owned()))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[tokio::test]
    async fn positional_writer_preallocates_and_writes_out_of_order_chunks() {
        let tmp = TempDir::new().expect("tempdir");
        let part_path = tmp.path().join("sample.bin.dropdock.part");

        let handle = WriterHandle::open(&part_path, Some(10))
            .await
            .expect("open writer");
        handle
            .writer
            .write_at(5, Bytes::from_static(b"WORLD"))
            .await
            .expect("write second half");
        handle
            .writer
            .write_at(0, Bytes::from_static(b"HELLO"))
            .await
            .expect("write first half");
        handle.finish().await.expect("finish");

        let bytes = std::fs::read(&part_path).expect("read part file");
        assert_eq!(&bytes, b"HELLOWORLD");
    }
}
