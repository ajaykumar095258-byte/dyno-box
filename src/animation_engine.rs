//! Long-form, non-looping animation timeline primitives for DYNO Part 4.
//!
//! This module represents animation as authored scene objects and time-based
//! motion tracks. Frames are sampled directly from the timeline; no source
//! image is warped and no loop is repeated to fill the requested duration.
//! A renderer/encoder can consume samples incrementally without retaining a
//! complete movie in memory.

pub const MIN_ANIMATION_DURATION_MS: u64 = 600_000;
pub const MAX_ANIMATION_DURATION_MS: u64 = 3_600_000;
pub const MAX_ANIMATION_FPS: u32 = 60;
pub const MAX_SCENE_OBJECTS: usize = 4_096;
pub const MAX_KEYFRAMES_PER_TRACK: usize = 100_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnimationError {
    InvalidDuration,
    InvalidFrameRate,
    InvalidDimensions,
    ObjectLimit,
    InvalidObject,
    InvalidTrack,
    KeyframeLimit,
    TimeOutOfRange,
    FrameOverflow,
}
impl std::fmt::Display for AnimationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for AnimationError {}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AnimationSpec {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub duration_ms: u64,
}
impl AnimationSpec {
    pub fn new(width: u32, height: u32, fps: u32, duration_ms: u64) -> Result<Self, AnimationError> {
        if width == 0 || height == 0 || width > 16_384 || height > 16_384 {
            return Err(AnimationError::InvalidDimensions);
        }
        if fps == 0 || fps > MAX_ANIMATION_FPS {
            return Err(AnimationError::InvalidFrameRate);
        }
        if !(MIN_ANIMATION_DURATION_MS..=MAX_ANIMATION_DURATION_MS).contains(&duration_ms) {
            return Err(AnimationError::InvalidDuration);
        }
        let spec = Self { width, height, fps, duration_ms };
        spec.frame_count()?;
        Ok(spec)
    }

    /// Number of frames in the half-open timeline [0, duration).
    pub fn frame_count(self) -> Result<u64, AnimationError> {
        self.duration_ms
            .checked_mul(self.fps as u64)
            .map(|n| n / 1_000)
            .filter(|n| *n > 0)
            .ok_or(AnimationError::FrameOverflow)
    }

    pub fn frame_time_ms(self, frame_index: u64) -> Result<u64, AnimationError> {
        if frame_index >= self.frame_count()? {
            return Err(AnimationError::TimeOutOfRange);
        }
        frame_index.checked_mul(1_000)
            .map(|n| n / self.fps as u64)
            .ok_or(AnimationError::FrameOverflow)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShapeKind {
    Ellipse,
    Rectangle,
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Transform {
    pub x: f64,
    pub y: f64,
    pub scale_x: f64,
    pub scale_y: f64,
    pub rotation_radians: f64,
    pub opacity: f64,
}
impl Transform {
    pub const IDENTITY: Self = Self {
        x: 0.0, y: 0.0, scale_x: 1.0, scale_y: 1.0,
        rotation_radians: 0.0, opacity: 1.0,
    };
    fn validate(self) -> bool {
        [self.x, self.y, self.scale_x, self.scale_y, self.rotation_radians, self.opacity]
            .iter().all(|v| v.is_finite())
            && self.scale_x > 0.0 && self.scale_y > 0.0
            && (0.0..=1.0).contains(&self.opacity)
    }
    fn interpolate(self, rhs: Self, t: f64) -> Self {
        let lerp = |a: f64, b: f64| a + (b - a) * t;
        Self {
            x: lerp(self.x, rhs.x),
            y: lerp(self.y, rhs.y),
            scale_x: lerp(self.scale_x, rhs.scale_x),
            scale_y: lerp(self.scale_y, rhs.scale_y),
            rotation_radians: lerp(self.rotation_radians, rhs.rotation_radians),
            opacity: lerp(self.opacity, rhs.opacity),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SceneObject {
    pub id: u64,
    pub shape: ShapeKind,
    /// RGBA color in linear 8-bit channel values.
    pub color: [u8; 4],
    pub base: Transform,
}
impl SceneObject {
    pub fn validate(&self) -> Result<(), AnimationError> {
        if self.id == 0 || !self.base.validate() {
            return Err(AnimationError::InvalidObject);
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Easing {
    Linear,
    SmoothStep,
    EaseIn,
    EaseOut,
}
impl Easing {
    fn apply(self, t: f64) -> f64 {
        match self {
            Self::Linear => t,
            Self::SmoothStep => t * t * (3.0 - 2.0 * t),
            Self::EaseIn => t * t,
            Self::EaseOut => 1.0 - (1.0 - t) * (1.0 - t),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Keyframe {
    pub time_ms: u64,
    pub value: Transform,
    pub easing_to_next: Easing,
}
#[derive(Debug, Clone, PartialEq)]
pub struct MotionTrack {
    pub object_id: u64,
    pub keyframes: Vec<Keyframe>,
}
impl MotionTrack {
    pub fn new(object_id: u64, keyframes: Vec<Keyframe>) -> Result<Self, AnimationError> {
        if object_id == 0 || keyframes.is_empty() {
            return Err(AnimationError::InvalidTrack);
        }
        if keyframes.len() > MAX_KEYFRAMES_PER_TRACK {
            return Err(AnimationError::KeyframeLimit);
        }
        let mut previous = None;
        for key in &keyframes {
            if !key.value.validate() || previous.is_some_and(|t| key.time_ms <= t) {
                return Err(AnimationError::InvalidTrack);
            }
            previous = Some(key.time_ms);
        }
        Ok(Self { object_id, keyframes })
    }

    pub fn sample(&self, time_ms: u64) -> Transform {
        let first = self.keyframes[0];
        if time_ms <= first.time_ms {
            return first.value;
        }
        let last = *self.keyframes.last().expect("validated non-empty track");
        if time_ms >= last.time_ms {
            return last.value;
        }
        let upper = self.keyframes.partition_point(|key| key.time_ms < time_ms);
        let a = self.keyframes[upper - 1];
        let b = self.keyframes[upper];
        let span = (b.time_ms - a.time_ms) as f64;
        let raw = (time_ms - a.time_ms) as f64 / span;
        a.value.interpolate(b.value, a.easing_to_next.apply(raw))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SampledObject {
    pub object: SceneObject,
    pub transform: Transform,
}
#[derive(Debug, Clone, PartialEq)]
pub struct AnimationFrame {
    pub index: u64,
    pub time_ms: u64,
    pub objects: Vec<SampledObject>,
}

#[derive(Debug, Clone, Default)]
pub struct AnimationTimeline {
    objects: Vec<SceneObject>,
    tracks: Vec<MotionTrack>,
}
impl AnimationTimeline {
    pub fn new() -> Self { Self::default() }

    pub fn add_object(&mut self, object: SceneObject) -> Result<(), AnimationError> {
        object.validate()?;
        if self.objects.iter().any(|existing| existing.id == object.id) {
            return Err(AnimationError::InvalidObject);
        }
        if self.objects.len() >= MAX_SCENE_OBJECTS {
            return Err(AnimationError::ObjectLimit);
        }
        self.objects.push(object);
        Ok(())
    }

    pub fn add_track(&mut self, track: MotionTrack) -> Result<(), AnimationError> {
        if !self.objects.iter().any(|object| object.id == track.object_id)
            || self.tracks.iter().any(|existing| existing.object_id == track.object_id)
        {
            return Err(AnimationError::InvalidTrack);
        }
        self.tracks.push(track);
        Ok(())
    }

    /// Samples one frame from authored scene geometry and motion tracks.
    /// Time is monotonic; no frame is repeated to extend the project.
    pub fn sample_frame(&self, spec: AnimationSpec, frame_index: u64) -> Result<AnimationFrame, AnimationError> {
        let time_ms = spec.frame_time_ms(frame_index)?;
        let objects = self.objects.iter().map(|object| {
            let transform = self.tracks.iter()
                .find(|track| track.object_id == object.id)
                .map_or(object.base, |track| track.sample(time_ms));
            SampledObject { object: object.clone(), transform }
        }).collect();
        Ok(AnimationFrame { index: frame_index, time_ms, objects })
    }

    pub fn sample_range<'a>(
        &'a self,
        spec: AnimationSpec,
        start_frame: u64,
        end_frame_exclusive: u64,
    ) -> Result<AnimationFrameIter<'a>, AnimationError> {
        let total = spec.frame_count()?;
        if start_frame > end_frame_exclusive || end_frame_exclusive > total {
            return Err(AnimationError::TimeOutOfRange);
        }
        Ok(AnimationFrameIter { timeline: self, spec, next: start_frame, end: end_frame_exclusive })
    }

    pub fn object_count(&self) -> usize { self.objects.len() }
    pub fn track_count(&self) -> usize { self.tracks.len() }
}

pub struct AnimationFrameIter<'a> {
    timeline: &'a AnimationTimeline,
    spec: AnimationSpec,
    next: u64,
    end: u64,
}
impl Iterator for AnimationFrameIter<'_> {
    type Item = Result<AnimationFrame, AnimationError>;
    fn next(&mut self) -> Option<Self::Item> {
        if self.next >= self.end { return None; }
        let index = self.next;
        self.next += 1;
        Some(self.timeline.sample_frame(self.spec, index))
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        let remaining = (self.end - self.next).min(usize::MAX as u64) as usize;
        (remaining, Some(remaining))
    }
}
impl ExactSizeIterator for AnimationFrameIter<'_> {}

#[cfg(test)]
mod tests {
    use super::*;

    fn object(id: u64) -> SceneObject {
        SceneObject {
            id, shape: ShapeKind::Ellipse, color: [255, 80, 80, 255],
            base: Transform::IDENTITY,
        }
    }
    fn spec() -> AnimationSpec {
        AnimationSpec::new(1920, 1080, 24, 600_000).unwrap()
    }

    #[test]
    fn supports_ten_minutes_and_one_hour_without_materializing_frames() {
        let ten_minutes = spec();
        let one_hour = AnimationSpec::new(1920, 1080, 24, 3_600_000).unwrap();
        assert_eq!(ten_minutes.frame_count().unwrap(), 864_000);
        assert_eq!(one_hour.frame_count().unwrap(), 5_184_000);
    }

    #[test]
    fn frame_stream_is_bounded_to_requested_range_and_non_looping() {
        let timeline = AnimationTimeline::new();
        let frames: Vec<_> = timeline.sample_range(spec(), 10, 14).unwrap().collect();
        assert_eq!(frames.len(), 4);
        assert_eq!(frames[0].as_ref().unwrap().index, 10);
        assert_eq!(frames[3].as_ref().unwrap().index, 13);
        assert!(timeline.sample_frame(spec(), spec().frame_count().unwrap()).is_err());
    }

    #[test]
    fn keyframes_interpolate_motion_smoothly() {
        let track = MotionTrack::new(7, vec![
            Keyframe { time_ms: 0, value: Transform::IDENTITY, easing_to_next: Easing::SmoothStep },
            Keyframe { time_ms: 1_000, value: Transform { x: 100.0, ..Transform::IDENTITY }, easing_to_next: Easing::Linear },
        ]).unwrap();
        let mid = track.sample(500);
        assert!((mid.x - 50.0).abs() < 1e-9);
        assert_eq!(track.sample(1_500).x, 100.0);
    }

    #[test]
    fn rejects_duplicate_ids_and_invalid_tracks() {
        let mut timeline = AnimationTimeline::new();
        timeline.add_object(object(7)).unwrap();
        assert_eq!(timeline.add_object(object(7)), Err(AnimationError::InvalidObject));
        assert_eq!(timeline.add_track(MotionTrack::new(9, vec![
            Keyframe { time_ms: 0, value: Transform::IDENTITY, easing_to_next: Easing::Linear }
        ]).unwrap()), Err(AnimationError::InvalidTrack));
    }
}
