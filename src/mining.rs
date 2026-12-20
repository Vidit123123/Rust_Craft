//! Hold-to-break logic: each block takes time to break, and there is a short delay after
//! every broken block before the next one can start (no more instant spam-breaking).
use crate::block::BlockId;

pub const AFTER_BREAK_DELAY: f32 = 0.25;
pub const FULL_INVENTORY_DELAY: f32 = 0.6;
pub const CREATIVE_BREAK_DELAY: f32 = 0.15;

pub type Target = ((i32, i32, i32), BlockId);

#[derive(Default)]
pub struct Miner {
    pub target: Option<Target>,
    pub progress: f32,
    pub cooldown: f32,
    /// Creative mode: breakable blocks pop instantly (with a short repeat delay).
    pub instant: bool,
}

impl Miner {
    pub fn reset(&mut self) {
        self.target = None;
        self.progress = 0.0;
    }

    /// 0.0..1.0 progress of the block currently being broken.
    pub fn fraction(&self) -> f32 {
        match self.target {
            Some((_, b)) if b.break_time() > 0.0 => (self.progress / b.break_time()).clamp(0.0, 1.0),
            _ => 0.0,
        }
    }

    /// Advance mining. `holding`: left mouse held while playing. `aim`: block under the
    /// crosshair. `can_collect`: inventory has room for the drop. `speed_mult`: tool speed multiplier.
    pub fn update(
        &mut self,
        dt: f32,
        holding: bool,
        aim: Option<Target>,
        can_collect: bool,
        speed_mult: f32,
    ) -> Option<Target> {
        self.cooldown = (self.cooldown - dt).max(0.0);
        if !holding || self.cooldown > 0.0 {
            self.reset();
            return None;
        }
        let Some(aim) = aim.filter(|(_, b)| b.is_breakable()) else {
            self.reset();
            return None;
        };
        if self.instant {
            self.reset();
            self.cooldown = CREATIVE_BREAK_DELAY;
            return Some(aim);
        }
        if self.target != Some(aim) {
            self.target = Some(aim);
            self.progress = 0.0;
        }
        self.progress += dt * speed_mult.max(1.0);
        if self.progress >= aim.1.break_time() {
            self.reset();
            if !can_collect {
                self.cooldown = FULL_INVENTORY_DELAY;
                return None;
            }
            self.cooldown = AFTER_BREAK_DELAY;
            return Some(aim);
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const P: (i32, i32, i32) = (1, 2, 3);

    fn run(m: &mut Miner, secs: f32, aim: Option<Target>) -> Option<Target> {
        let mut t = 0.0;
        while t < secs {
            if let Some(done) = m.update(1.0 / 60.0, true, aim, true, 1.0) {
                return Some(done);
            }
            t += 1.0 / 60.0;
        }
        None
    }

    #[test]
    fn stone_takes_its_time_dirt_is_faster() {
        let mut m = Miner::default();
        assert!(run(&mut m, BlockId::Stone.break_time() - 0.2, Some((P, BlockId::Stone))).is_none());
        let mut m = Miner::default();
        assert!(run(&mut m, BlockId::Stone.break_time() + 0.1, Some((P, BlockId::Stone))).is_some());
        let mut m = Miner::default();
        assert!(run(&mut m, BlockId::Dirt.break_time() + 0.1, Some((P, BlockId::Dirt))).is_some());
        assert!(BlockId::Dirt.break_time() < BlockId::Stone.break_time());
    }

    #[test]
    fn creative_breaks_instantly_but_still_pauses_between_blocks() {
        let mut m = Miner { instant: true, ..Default::default() };
        let aim = Some((P, BlockId::Stone));
        assert!(m.update(1.0 / 60.0, true, aim, true, 1.0).is_some(), "first frame breaks it");
        assert!(m.update(1.0 / 60.0, true, aim, true, 1.0).is_none(), "short repeat delay");
        let mut t = 0.0;
        let mut broke = false;
        while t < 0.3 {
            broke |= m.update(1.0 / 60.0, true, aim, true, 1.0).is_some();
            t += 1.0 / 60.0;
        }
        assert!(broke, "keeps breaking while held");
        assert!(m.update(1.0 / 60.0, true, Some((P, BlockId::Bedrock)), true, 1.0).is_none(), "bedrock stays unbreakable");
    }

    #[test]
    fn delay_after_each_break() {
        let mut m = Miner::default();
        let aim = Some((P, BlockId::Dirt));
        assert!(run(&mut m, 5.0, aim).is_some());
        // right after breaking, nothing can progress for AFTER_BREAK_DELAY
        let mut t = 0.0;
        while t < AFTER_BREAK_DELAY - 0.05 {
            assert!(m.update(1.0 / 60.0, true, aim, true, 1.0).is_none());
            assert_eq!(m.progress, 0.0);
            t += 1.0 / 60.0;
        }
    }

    #[test]
    fn switching_target_or_releasing_resets() {
        let mut m = Miner::default();
        let a = Some((P, BlockId::Stone));
        run(&mut m, 1.0, a);
        assert!(m.fraction() > 0.2);
        m.update(1.0 / 60.0, true, Some(((9, 9, 9), BlockId::Stone)), true, 1.0);
        assert!(m.fraction() < 0.05);
        run(&mut m, 1.0, a);
        m.update(1.0 / 60.0, false, a, true, 1.0);
        assert_eq!(m.fraction(), 0.0);
    }

    #[test]
    fn bedrock_and_full_inventory_do_not_break() {
        let mut m = Miner::default();
        assert!(run(&mut m, 30.0, Some((P, BlockId::Bedrock))).is_none());
        let mut m = Miner::default();
        let mut got = false;
        for _ in 0..600 {
            got |= m.update(1.0 / 60.0, true, Some((P, BlockId::Dirt)), false, 1.0).is_some();
        }
        assert!(!got);
    }
}
