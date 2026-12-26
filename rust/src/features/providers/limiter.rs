//! O teto de pedidos de cada provedor: um balde de fichas que se enche com o
//! tempo.

use std::{
    collections::HashMap,
    sync::{Mutex, PoisonError},
    time::{Duration, Instant},
};

use super::definition::RateLimit;

/// Para quem não declara nenhum.
const DEFAULT: RateLimit = RateLimit {
    per_second: 20.0,
    burst: 10.0,
};

/// A parte do balde que o trabalho de fundo deixa para quem está na tela.
const RESERVED: f64 = 0.2;

/// Quanto quem pede aceita esperar por uma ficha.
#[derive(Clone, Copy, Default)]
pub struct Patience {
    pub wait: Duration,
    pub background: bool,
}

struct Bucket {
    tokens: f64,
    filled_at: Instant,
}

#[derive(Default)]
pub struct Limiter(Mutex<HashMap<String, Bucket>>);

impl Limiter {
    /// Pega uma ficha e devolve quanto falta para ela valer, ou `None` se demoraria
    /// mais do que a paciência. A ficha futura já sai do balde, e é o que põe quem
    /// espera em fila.
    pub fn take(
        &self,
        provider: &str,
        limit: Option<RateLimit>,
        patience: Patience,
        now: Instant,
    ) -> Option<Duration> {
        let RateLimit { per_second, burst } = limit.unwrap_or(DEFAULT);
        let mut buckets = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let bucket = buckets.entry(provider.to_owned()).or_insert(Bucket {
            tokens: burst,
            filled_at: now,
        });
        let elapsed = now.saturating_duration_since(bucket.filled_at);
        bucket.tokens = burst.min(bucket.tokens + elapsed.as_secs_f64() * per_second);
        bucket.filled_at = now;

        let floor = if patience.background {
            burst * RESERVED
        } else {
            0.0
        };
        let missing = (1.0 + floor - bucket.tokens).max(0.0);
        let wait = if missing > 0.0 {
            // Sem reposição a conta é infinita, e isso não é uma duração.
            Duration::try_from_secs_f64(missing / per_second).ok()?
        } else {
            Duration::ZERO
        };
        if wait > patience.wait {
            return None;
        }
        bucket.tokens -= 1.0;
        Some(wait)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: Patience = Patience {
        wait: Duration::ZERO,
        background: false,
    };

    fn limit(per_second: f64, burst: f64) -> Option<RateLimit> {
        Some(RateLimit { per_second, burst })
    }

    #[test]
    fn serves_the_burst_and_refills_with_time() {
        let limiter = Limiter::default();
        let start = Instant::now();
        let take = |after_ms| {
            let at = start + Duration::from_millis(after_ms);
            limiter.take("a", limit(2.0, 2.0), NOW, at)
        };
        assert_eq!(take(0), Some(Duration::ZERO));
        assert_eq!(take(0), Some(Duration::ZERO));
        assert_eq!(take(0), None);
        assert_eq!(take(499), None);
        assert_eq!(take(500), Some(Duration::ZERO));
        // Parado, ele enche até a rajada, e não além.
        assert_eq!(take(60_000), Some(Duration::ZERO));
        assert_eq!(take(60_000), Some(Duration::ZERO));
        assert_eq!(take(60_000), None);
        // E o de um provedor não é o de outro.
        let other = limiter.take("b", limit(2.0, 2.0), NOW, start);
        assert_eq!(other, Some(Duration::ZERO));
    }

    #[test]
    fn lines_up_whoever_accepts_waiting() {
        let limiter = Limiter::default();
        let now = Instant::now();
        let patient = Patience {
            wait: Duration::from_secs(2),
            background: false,
        };
        let waits: Vec<_> = (0..4)
            .map(|_| limiter.take("a", limit(1.0, 1.0), patient, now))
            .collect();
        let seconds = |seconds| Some(Duration::from_secs(seconds));
        assert_eq!(waits, [seconds(0), seconds(1), seconds(2), None]);
    }

    #[test]
    fn leaves_room_for_whoever_is_on_the_screen() {
        let limiter = Limiter::default();
        let now = Instant::now();
        let background = Patience {
            wait: Duration::ZERO,
            background: true,
        };
        let served = |patience| {
            (0..20)
                .take_while(|_| limiter.take("a", limit(1.0, 10.0), patience, now).is_some())
                .count()
        };
        assert_eq!(served(background), 8);
        assert_eq!(served(NOW), 2);
    }

    #[test]
    fn never_waits_for_a_bucket_that_does_not_refill() {
        let limiter = Limiter::default();
        let forever = Patience {
            wait: Duration::MAX,
            background: false,
        };
        let take = || limiter.take("a", limit(0.0, 1.0), forever, Instant::now());
        assert!(take().is_some());
        assert!(take().is_none());
    }
}
