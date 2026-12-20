use eframe::egui;

pub(super) fn ease_out(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(3)
}

pub(super) fn ease_in_out(t: f32) -> f32 {
    if t < 0.5 {
        4.0 * t.powi(3)
    } else {
        1.0 - 4.0 * (1.0 - t).powi(3)
    }
}

#[derive(Clone, Copy)]
pub(super) struct Motion<T> {
    from: T,
    to: T,
    started: f64,
}

impl<T: Copy> Motion<T> {
    pub(super) fn new(from: T, to: T, started: f64) -> Self {
        Self { from, to, started }
    }

    pub(super) fn sample(
        &self,
        now: f64,
        duration: f32,
        ease: fn(f32) -> f32,
        interpolate: impl Fn(T, T, f32) -> T,
    ) -> (T, bool) {
        let progress = ((now - self.started) as f32 / duration).clamp(0.0, 1.0);
        (
            interpolate(self.from, self.to, ease(progress)),
            progress < 1.0,
        )
    }
}

pub(super) fn target<T: Copy + PartialEq + Send + Sync + 'static>(
    ctx: &egui::Context,
    id: egui::Id,
    to: T,
    duration: f32,
    ease: fn(f32) -> f32,
    interpolate: impl Fn(T, T, f32) -> T,
) -> T {
    let now = ctx.input(|input| input.time);
    let (current, active) = ctx.data_mut(|data| {
        let motion = data.get_temp_mut_or_insert_with(id, || Motion::new(to, to, now));
        if motion.to != to {
            let (current, _) = motion.sample(now, duration, ease, &interpolate);
            *motion = Motion::new(current, to, now);
        }
        if motion.from == motion.to {
            return (to, false);
        }
        let (current, active) = motion.sample(now, duration, ease, interpolate);
        if !active {
            *motion = Motion::new(to, to, now);
        }
        (current, active)
    });
    if active {
        ctx.request_repaint();
    }
    current
}

#[cfg(test)]
mod tests {
    use super::*;

    // Проверяет сохранение текущего положения при прерывании анимации перехода.
    #[test]
    fn interrupted_transition_keeps_its_current_position() {
        let ctx = egui::Context::default();
        let id = egui::Id::unique("transition");
        let frame = |time, destination| {
            ctx.begin_pass(egui::RawInput {
                time: Some(time),
                ..Default::default()
            });
            let current = target(&ctx, id, destination, 0.220, ease_out, |from, to, t| {
                egui::lerp(from..=to, t)
            });
            ctx.end_pass().textures_delta.clear();
            current
        };
        assert_eq!(frame(0.0, 0.0), 0.0);
        assert_eq!(frame(0.02, 1.0), 0.0);
        let midpoint = frame(0.13, 1.0);
        assert!(midpoint > 0.5 && midpoint < 1.0);
        assert_eq!(frame(0.13, 0.0), midpoint);
        assert_eq!(frame(0.36, 0.0), 0.0);
    }
}
