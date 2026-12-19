use serde::Serialize;

/// The clock stops at 120:59; keep in sync with maxClockMs in components/game-clock.tsx.
pub const MAX_MS: i64 = (121 * 60 - 1) * 1000;

/// A game's clock as of now. `run` is how long the clock has actually run, which nudging the clock doesn't change.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct Clock {
    pub elapsed: i64,
    pub running: bool,
    pub run: i64,
}

impl Clock {
    pub fn of(elapsed: i64, banked_ms: i64, started_ms: Option<i64>) -> Self {
        Self {
            elapsed: MAX_MS.min(elapsed + since_start(started_ms)),
            running: started_ms.is_some(),
            run: run_ms(banked_ms, started_ms),
        }
    }
}

/// How long the clock has actually run, in milliseconds.
pub fn run_ms(banked_ms: i64, started_ms: Option<i64>) -> i64 {
    banked_ms + since_start(started_ms)
}

pub fn now_ms() -> i64 {
    laravel::now().timestamp().as_millisecond()
}

fn since_start(started_ms: Option<i64>) -> i64 {
    started_ms.map_or(0, |started| 0.max(now_ms() - started))
}

#[cfg(test)]
mod tests {
    #[test]
    fn max_matches_the_clock_validation_limit() {
        assert_eq!(super::MAX_MS, 7_259_000);
    }
}
