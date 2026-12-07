//! Per-subscriber subscription state: pause, layer and the keyframe the two imply.
//!
//! Resuming or switching layers means the decoder loses its reference, so both
//! require a fresh keyframe. Pausing does not. The state is pure, so the rules
//! are tested without an engine.

/// Pause flag and desired simulcast layer of one subscription.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct SubscriptionState {
    paused: bool,
    desired_layer: Option<String>,
    needs_keyframe: bool,
}

impl SubscriptionState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_paused(&self) -> bool {
        self.paused
    }

    pub fn desired_layer(&self) -> Option<&str> {
        self.desired_layer.as_deref()
    }

    /// Whether the next forwarded packet must be a keyframe.
    pub fn needs_keyframe(&self) -> bool {
        self.needs_keyframe
    }

    /// Marks that a keyframe was forwarded and the reference is valid again.
    pub fn clear_keyframe(&mut self) {
        self.needs_keyframe = false;
    }

    /// Pauses the subscription. Returns whether anything changed.
    pub fn pause(&mut self) -> bool {
        let changed = !self.paused;
        self.paused = true;
        changed
    }

    /// Resumes the subscription; a keyframe is required first.
    pub fn resume(&mut self) -> bool {
        let changed = self.paused;
        self.paused = false;
        if changed {
            self.needs_keyframe = true;
        }
        changed
    }

    /// Selects a simulcast layer. A different layer requires a keyframe.
    pub fn select_layer(&mut self, rid: &str) -> bool {
        if self.desired_layer.as_deref() == Some(rid) {
            return false;
        }

        self.desired_layer = Some(rid.to_owned());
        self.needs_keyframe = true;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::SubscriptionState;

    #[test]
    fn pausing_does_not_need_a_keyframe() {
        let mut slot = SubscriptionState::new();
        assert!(slot.pause());
        assert!(!slot.pause(), "idempotent");
        assert!(!slot.needs_keyframe());
        assert!(slot.is_paused());
    }

    #[test]
    fn resuming_requires_a_keyframe() {
        let mut slot = SubscriptionState::new();
        slot.pause();
        assert!(slot.resume());
        assert!(slot.needs_keyframe());
        assert!(!slot.is_paused());

        slot.clear_keyframe();
        assert!(!slot.needs_keyframe());
    }

    #[test]
    fn selecting_the_same_layer_is_a_no_op() {
        let mut slot = SubscriptionState::new();
        assert!(slot.select_layer("h"));
        slot.clear_keyframe();

        assert!(!slot.select_layer("h"));
        assert!(!slot.needs_keyframe());
    }

    #[test]
    fn switching_layers_requires_a_keyframe() {
        let mut slot = SubscriptionState::new();
        slot.select_layer("h");
        slot.clear_keyframe();

        assert!(slot.select_layer("l"));
        assert_eq!(slot.desired_layer(), Some("l"));
        assert!(slot.needs_keyframe());
    }

    #[test]
    fn resume_without_pause_changes_nothing() {
        let mut slot = SubscriptionState::new();
        assert!(!slot.resume());
        assert!(!slot.needs_keyframe());
    }
}
