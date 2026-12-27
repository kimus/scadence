use std::path::Path;
use std::ptr::{self, NonNull};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use block2::RcBlock;
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::AnyObject;
use objc2_av_foundation::{
    AVAssetWriter, AVAssetWriterInput, AVAssetWriterInputPixelBufferAdaptor, AVAssetWriterStatus,
    AVFileTypeMPEG4, AVMediaTypeVideo, AVVideoCodecKey, AVVideoCodecTypeH264, AVVideoHeightKey,
    AVVideoWidthKey,
};
use objc2_core_foundation::CFRetained;
use objc2_core_media::CMTime;
use objc2_core_video::{
    CVPixelBuffer, CVPixelBufferCreate, CVPixelBufferGetBaseAddress, CVPixelBufferGetBytesPerRow,
    CVPixelBufferGetDataSize, CVPixelBufferLockBaseAddress, CVPixelBufferLockFlags,
    CVPixelBufferUnlockBaseAddress, kCVPixelFormatType_32BGRA, kCVReturnSuccess,
};
use objc2_foundation::{NSDictionary, NSNumber, NSString, NSURL};

const WAIT: Duration = Duration::from_secs(30);

/// One AVFoundation writer, confined to its calling thread. Inputs are tightly packed RGBA8.
pub struct Encoder {
    writer: Retained<AVAssetWriter>,
    input: Retained<AVAssetWriterInput>,
    adaptor: Retained<AVAssetWriterInputPixelBufferAdaptor>,
    width: usize,
    height: usize,
    fps: i32,
    frames: i64,
}

impl Encoder {
    /// Start a video-only H.264 writer at a new destination. Does not replace existing files.
    pub fn new(path: &Path, width: u32, height: u32, fps: u32) -> Result<Self, String> {
        if width == 0 || height == 0 || !width.is_multiple_of(2) || !height.is_multiple_of(2) {
            return Err("H.264 requires positive, even movie dimensions".into());
        }
        if (width as usize)
            .checked_mul(height as usize)
            .and_then(|n| n.checked_mul(4))
            .is_none()
        {
            return Err("Movie frame is too large".into());
        }
        let fps = i32::try_from(fps)
            .ok()
            .filter(|fps| *fps > 0)
            .ok_or("Invalid movie frame rate")?;
        let url = NSURL::from_file_path(path).ok_or("Invalid movie destination path")?;
        autoreleasepool(|_| {
            // SAFETY: The keys and values are Apple's declared video settings types. We start one
            // new video-only writer and attach exactly one input and one adaptor before writing.
            unsafe {
                let format = AVFileTypeMPEG4.ok_or("AVFoundation MP4 output is unavailable")?;
                let media = AVMediaTypeVideo.ok_or("AVFoundation video input is unavailable")?;
                let codec = AVVideoCodecTypeH264.ok_or("AVFoundation H.264 is unavailable")?;
                let writer = AVAssetWriter::assetWriterWithURL_fileType_error(&url, format)
                    .map_err(|error| error.localizedDescription().to_string())?;
                let width_number = NSNumber::new_u32(width);
                let height_number = NSNumber::new_u32(height);
                let settings = NSDictionary::<NSString, AnyObject>::from_slices(
                    &[
                        AVVideoCodecKey.ok_or("AVFoundation has no video codec key")?,
                        AVVideoWidthKey.ok_or("AVFoundation has no width key")?,
                        AVVideoHeightKey.ok_or("AVFoundation has no height key")?,
                    ],
                    &[codec, &width_number, &height_number],
                );
                if !writer.canApplyOutputSettings_forMediaType(Some(&settings), media) {
                    return Err("AVFoundation cannot encode H.264 at these dimensions".into());
                }
                let input = AVAssetWriterInput::assetWriterInputWithMediaType_outputSettings(
                    media,
                    Some(&settings),
                );
                let adaptor = AVAssetWriterInputPixelBufferAdaptor::assetWriterInputPixelBufferAdaptorWithAssetWriterInput_sourcePixelBufferAttributes(&input, None);
                if !writer.canAddInput(&input) {
                    return Err(writer_error(&writer, "Cannot attach the H.264 encoder"));
                }
                writer.addInput(&input);
                if !writer.startWriting() {
                    return Err(writer_error(&writer, "Cannot start the H.264 encoder"));
                }
                writer.startSessionAtSourceTime(CMTime::new(0, fps));
                Ok(Self {
                    writer,
                    input,
                    adaptor,
                    width: width as usize,
                    height: height as usize,
                    fps,
                    frames: 0,
                })
            }
        })
    }

    /// Append the next frame at the fixed frame rate supplied to `new`.
    pub fn write_rgba(&mut self, pixels: &[u8]) -> Result<(), String> {
        if pixels.len() != self.width * self.height * 4 {
            return Err("Unexpected RGBA movie frame size".into());
        }
        autoreleasepool(|_| {
            let buffer = bgra_buffer(self.width, self.height, pixels)?;
            let start = Instant::now();
            // SAFETY: This is the only producer for this started session. The buffer is owned
            // until append returns and is never modified after being handed to AVFoundation.
            unsafe {
                while !self.input.isReadyForMoreMediaData() {
                    if self.writer.status() != AVAssetWriterStatus::Writing {
                        return Err(writer_error(&self.writer, "H.264 encoder stopped writing"));
                    }
                    if start.elapsed() >= WAIT {
                        return Err("Timed out waiting for the H.264 encoder".into());
                    }
                    std::thread::sleep(Duration::from_millis(1));
                }
                if !self.adaptor.appendPixelBuffer_withPresentationTime(
                    &buffer,
                    CMTime::new(self.frames, self.fps),
                ) {
                    return Err(writer_error(&self.writer, "Could not append a video frame"));
                }
            }
            self.frames += 1;
            Ok(())
        })
    }

    /// Flush the last frames and write the MP4 container before returning.
    pub fn finish(self) -> Result<(), String> {
        if self.frames == 0 {
            return Err("Cannot finish a movie without any frames".into());
        }
        autoreleasepool(|_| {
            let (send, receive) = mpsc::channel();
            let complete = RcBlock::new(move || {
                let _ = send.send(());
            });
            // SAFETY: No frame appends can run after taking ownership of the writer. Apple
            // copies the block, which captures only a thread-safe Rust channel sender.
            unsafe {
                self.writer
                    .endSessionAtSourceTime(CMTime::new(self.frames, self.fps));
                self.input.markAsFinished();
                self.writer.finishWritingWithCompletionHandler(&complete);
            }
            receive
                .recv_timeout(WAIT)
                .map_err(|_| "Timed out finalizing the MP4".to_owned())?;
            // SAFETY: AVAssetWriter exposes its final status after the completion callback.
            if unsafe { self.writer.status() } != AVAssetWriterStatus::Completed {
                return Err(writer_error(&self.writer, "Could not finish the MP4"));
            }
            Ok(())
        })
    }
}

impl Drop for Encoder {
    fn drop(&mut self) {
        // SAFETY: This writer is thread-confined. Cancel on error or early return, but never
        // cancel an output that AVFoundation has already completed.
        unsafe {
            if self.writer.status() == AVAssetWriterStatus::Writing {
                self.writer.cancelWriting();
            }
        }
    }
}

fn writer_error(writer: &AVAssetWriter, context: &str) -> String {
    // SAFETY: The writer is still owned by the caller and its error accessor is valid in any state.
    match unsafe { writer.error() } {
        Some(error) => format!("{context}: {}", error.localizedDescription()),
        None => context.to_owned(),
    }
}

fn bgra_buffer(
    width: usize,
    height: usize,
    rgba: &[u8],
) -> Result<CFRetained<CVPixelBuffer>, String> {
    let mut buffer = ptr::null_mut();
    // SAFETY: `buffer` is a valid out parameter and there are no optional color attributes.
    let status = unsafe {
        CVPixelBufferCreate(
            None,
            width,
            height,
            kCVPixelFormatType_32BGRA,
            None,
            NonNull::from(&mut buffer),
        )
    };
    if status != kCVReturnSuccess {
        return Err(format!("Cannot allocate movie pixel buffer ({status})"));
    }
    let buffer = NonNull::new(buffer).ok_or("CoreVideo returned no pixel buffer")?;
    // SAFETY: `CVPixelBufferCreate` returned an owned (+1) buffer on success.
    let buffer = unsafe { CFRetained::from_raw(buffer) };
    let flags = CVPixelBufferLockFlags::empty();
    // SAFETY: This freshly allocated buffer hasn't been shared with the writer yet.
    let status = unsafe { CVPixelBufferLockBaseAddress(&buffer, flags) };
    if status != kCVReturnSuccess {
        return Err(format!("Cannot lock movie pixel buffer ({status})"));
    }
    let result = copy_pixels(&buffer, width * 4, height, rgba);
    // SAFETY: Matches the successful write lock above. No slices escape `copy_pixels`.
    let status = unsafe { CVPixelBufferUnlockBaseAddress(&buffer, flags) };
    result?;
    if status != kCVReturnSuccess {
        return Err(format!("Cannot unlock movie pixel buffer ({status})"));
    }
    Ok(buffer)
}

fn copy_pixels(
    buffer: &CVPixelBuffer,
    row_bytes: usize,
    height: usize,
    rgba: &[u8],
) -> Result<(), String> {
    if row_bytes == 0 || row_bytes.checked_mul(height) != Some(rgba.len()) {
        return Err("Unexpected RGBA movie frame size".into());
    }
    let base = NonNull::new(CVPixelBufferGetBaseAddress(buffer).cast::<u8>())
        .ok_or("CoreVideo pixel buffer has no writable address")?;
    let stride = CVPixelBufferGetBytesPerRow(buffer);
    if stride < row_bytes
        || stride
            .checked_mul(height)
            .is_none_or(|size| size > CVPixelBufferGetDataSize(buffer))
    {
        return Err("Unexpected CoreVideo pixel buffer layout".into());
    }
    for (row, source) in rgba.chunks_exact(row_bytes).enumerate() {
        // SAFETY: The caller holds the write lock on a fresh BGRA buffer, the stride and extent
        // were checked, and the input cannot alias this allocation. Copy before forming a slice.
        let target = unsafe {
            let target = base.as_ptr().add(row * stride);
            ptr::copy_nonoverlapping(source.as_ptr(), target, row_bytes);
            std::slice::from_raw_parts_mut(target, row_bytes)
        };
        for pixel in target.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
            pixel[3] = 255;
        }
    }
    Ok(())
}
