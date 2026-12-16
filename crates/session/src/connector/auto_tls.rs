//! The automatic TLS mode. When the user made no TLS choice, a connector tries the
//! other mode once, but only after the server refused the first mode. A certificate
//! error never causes a connection without TLS.

use std::future::Future;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::text;

use super::fix::{host_fix, port_closed};
use super::target::{NetworkTarget, Tls, TlsFiles};
use super::{ConnectError, ErrorKind, Fix, TlsRefusal};

/// Keeps the mode that connected, so that later sessions of the pool use it directly.
#[derive(Debug, Default)]
pub struct AutoTls {
    chosen: Mutex<Option<Tls>>,
    /// The user accepted a connection without TLS to a remote server that has no TLS.
    /// A disconnect forgets it, so the next connect asks again.
    plain_allowed: AtomicBool,
}

impl AutoTls {
    /// Runs `open` with a target that has a resolved TLS mode. A target with an explicit
    /// mode gets one attempt. Returns the notice of a fallback to a connection without
    /// TLS.
    pub async fn connect<S, F, Fut>(
        &self,
        target: &NetworkTarget,
        open: F,
    ) -> Result<(S, Option<&'static str>), ConnectError>
    where
        F: Fn(NetworkTarget) -> Fut,
        Fut: Future<Output = Result<S, ConnectError>>,
    {
        match self.attempt(target, open).await {
            Ok(connected) => Ok(connected),
            Err(mut error) => {
                if error.kind == ErrorKind::Connection {
                    error.fix = match error.fix {
                        // The traffic goes to the local port of the command, so a check
                        // of the host of the connection tells nothing.
                        None | Some(Fix::Port | Fix::Host) if target.local_port.is_some() => {
                            Some(Fix::PreConnect)
                        }
                        None => host_fix(&target.address).await,
                        // Another address of the host can accept the port.
                        Some(Fix::Port) if !port_closed(&target.address).await => None,
                        fix => fix,
                    };
                }
                Err(error)
            }
        }
    }

    async fn attempt<S, F, Fut>(
        &self,
        target: &NetworkTarget,
        open: F,
    ) -> Result<(S, Option<&'static str>), ConnectError>
    where
        F: Fn(NetworkTarget) -> Fut,
        Fut: Future<Output = Result<S, ConnectError>>,
    {
        if target.tls != Tls::Auto {
            return open(target.clone())
                .await
                .map(|session| (session, None))
                .map_err(explicit_refusal);
        }
        if let Some(tls) = self.chosen() {
            return Ok((open(with_tls(target, tls)).await?, None));
        }
        let first = target.first_tls();
        let error = match open(with_tls(target, first.clone())).await {
            Ok(session) => {
                self.remember(first);
                return Ok((session, None));
            }
            Err(error) => error,
        };
        let (second, notice) = match (&first, error.tls_refused) {
            // A remote server without TLS would get the password without encryption, and
            // a machine on the way can forge the answer, so the user accepts it first.
            (Tls::Verify(_), Some(TlsRefusal::ServerHasNoTls))
                if !self.plain_allowed.load(Ordering::SeqCst) =>
            {
                let mut refusal = ConnectError::new(text::TLS_PLAIN_REFUSED)
                    .kind(error.kind)
                    .fix(Some(Fix::PlainFallback));
                refusal.tls_refused = error.tls_refused;
                return Err(refusal);
            }
            (Tls::Verify(_), Some(TlsRefusal::ServerHasNoTls)) => {
                (Tls::Disabled, Some(text::TLS_FALLBACK_NOTICE))
            }
            (Tls::Disabled, Some(TlsRefusal::ServerNeedsTls)) => {
                (Tls::Verify(TlsFiles::default()), None)
            }
            _ => return Err(error),
        };
        match open(with_tls(target, second.clone())).await {
            Ok(session) => {
                self.remember(second);
                Ok((session, notice))
            }
            Err(retry) => Err(both_failed(&first, &error, retry)),
        }
    }

    /// Accepts a connection without TLS to a remote server that answers that it has no
    /// TLS, until the next disconnect.
    pub fn allow_plain(&self) {
        self.plain_allowed.store(true, Ordering::SeqCst);
    }

    /// Forgets the mode that connected and the acceptance of a connection without TLS.
    /// The next connect after a disconnect tries the first mode again.
    pub fn forget(&self) {
        self.plain_allowed.store(false, Ordering::SeqCst);
        *self
            .chosen
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
    }

    fn chosen(&self) -> Option<Tls> {
        self.chosen
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    fn remember(&self, tls: Tls) {
        *self
            .chosen
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(tls);
    }
}

fn with_tls(target: &NetworkTarget, tls: Tls) -> NetworkTarget {
    NetworkTarget {
        tls,
        ..target.clone()
    }
}

/// A refusal of an explicit TLS mode asks for the other mode. A fix of the driver stays:
/// it reads a more exact cause, such as a rule of the server.
fn explicit_refusal(error: ConnectError) -> ConnectError {
    if error.fix.is_some() {
        return error;
    }
    let fix = match error.tls_refused {
        Some(TlsRefusal::ServerHasNoTls) => Some(Fix::TlsOff),
        Some(TlsRefusal::ServerNeedsTls) => Some(Fix::TlsOn),
        None => return error,
    };
    error.fix(fix)
}

/// Keeps the facts of the retry error and adds the message of the first attempt.
fn both_failed(first: &Tls, error: &ConnectError, mut retry: ConnectError) -> ConnectError {
    let (before, after) = match first {
        Tls::Disabled => ("Without TLS", "With TLS"),
        _ => ("With TLS", "Without TLS"),
    };
    retry.message = format!("{before}: {}. {after}: {}", error.message, retry.message);
    retry.tls_refused = None;
    retry
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;
    use crate::connector::target::{Address, DatabricksOptions, Engine, KafkaOptions};

    fn target(host: &str, tls: Tls) -> NetworkTarget {
        NetworkTarget {
            engine: Engine::Postgres,
            address: Address::Tcp {
                host: host.to_owned(),
                port: 5432,
            },
            user: "u".to_owned(),
            password: None,
            database: None,
            tls,
            kafka: KafkaOptions::default(),
            databricks: DatabricksOptions::default(),
            mongodb: Default::default(),
            elastic: Default::default(),
            http: Default::default(),
            local_port: None,
        }
    }

    /// Answers each attempt from its TLS mode and records the modes.
    fn run(
        auto: &AutoTls,
        target: &NetworkTarget,
        answer: impl Fn(&Tls) -> Result<(), ConnectError>,
    ) -> (Result<Option<&'static str>, ConnectError>, Vec<Tls>) {
        let attempts = Mutex::new(Vec::new());
        let calls = AtomicUsize::new(0);
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .expect("test runtime");
        let result = runtime.block_on(auto.connect(target, |resolved| {
            calls.fetch_add(1, Ordering::SeqCst);
            attempts.lock().unwrap().push(resolved.tls.clone());
            let result = answer(&resolved.tls);
            async move { result }
        }));
        let attempts = attempts.into_inner().unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), attempts.len());
        (result.map(|((), notice)| notice), attempts)
    }

    fn verify() -> Tls {
        Tls::Verify(TlsFiles::default())
    }

    fn refused(refusal: TlsRefusal) -> ConnectError {
        ConnectError::new("refused").tls_refused(refusal)
    }

    #[test]
    fn a_remote_server_without_tls_needs_the_acceptance_of_the_user() {
        let auto = AutoTls::default();
        let remote = target("db.example.test", Tls::Auto);
        let (result, attempts) = run(&auto, &remote, |tls| match tls {
            Tls::Verify(_) => Err(refused(TlsRefusal::ServerHasNoTls)),
            _ => Ok(()),
        });
        let error = result.unwrap_err();
        assert_eq!(error.fix, Some(Fix::PlainFallback));
        assert_eq!(error.message, text::TLS_PLAIN_REFUSED);
        assert_eq!(attempts, [verify()], "nothing travels without TLS");
    }

    #[test]
    fn a_disconnect_forgets_the_acceptance_of_a_connection_without_tls() {
        let auto = AutoTls::default();
        let remote = target("db.example.test", Tls::Auto);
        auto.allow_plain();
        auto.forget();
        let (result, attempts) = run(&auto, &remote, |tls| match tls {
            Tls::Verify(_) => Err(refused(TlsRefusal::ServerHasNoTls)),
            _ => Ok(()),
        });
        assert_eq!(result.unwrap_err().fix, Some(Fix::PlainFallback));
        assert_eq!(attempts, [verify()]);
    }

    #[test]
    fn a_remote_server_without_tls_connects_without_tls_with_a_notice() {
        let auto = AutoTls::default();
        let remote = target("db.example.test", Tls::Auto);
        auto.allow_plain();
        let (result, attempts) = run(&auto, &remote, |tls| match tls {
            Tls::Verify(_) => Err(refused(TlsRefusal::ServerHasNoTls)),
            _ => Ok(()),
        });
        assert_eq!(result.unwrap(), Some(text::TLS_FALLBACK_NOTICE));
        assert_eq!(attempts, [verify(), Tls::Disabled]);

        // The next session of the pool goes directly without TLS and without a notice.
        let (result, attempts) = run(&auto, &remote, |_| Ok(()));
        assert_eq!(result.unwrap(), None);
        assert_eq!(attempts, [Tls::Disabled]);
    }

    #[test]
    fn a_disconnect_forgets_the_fallback_and_tries_tls_first_again() {
        let auto = AutoTls::default();
        let remote = target("db.example.test", Tls::Auto);
        auto.allow_plain();
        let (result, _) = run(&auto, &remote, |tls| match tls {
            Tls::Verify(_) => Err(refused(TlsRefusal::ServerHasNoTls)),
            _ => Ok(()),
        });
        assert!(result.is_ok());
        auto.forget();
        // The server now has TLS. The next connect verifies it and writes no notice.
        let (result, attempts) = run(&auto, &remote, |_| Ok(()));
        assert_eq!(result.unwrap(), None);
        assert_eq!(attempts, [verify()]);
    }

    #[test]
    fn a_certificate_error_does_not_try_without_tls() {
        let auto = AutoTls::default();
        let remote = target("db.example.test", Tls::Auto);
        let (result, attempts) = run(&auto, &remote, |_| Err(ConnectError::new("bad cert")));
        assert_eq!(result.unwrap_err().message, "bad cert");
        assert_eq!(attempts, [verify()]);
    }

    #[test]
    fn a_local_server_that_needs_tls_connects_with_tls_without_a_notice() {
        let auto = AutoTls::default();
        let local = target("localhost", Tls::Auto);
        let (result, attempts) = run(&auto, &local, |tls| match tls {
            Tls::Disabled => Err(refused(TlsRefusal::ServerNeedsTls)),
            _ => Ok(()),
        });
        assert_eq!(result.unwrap(), None);
        assert_eq!(attempts, [Tls::Disabled, verify()]);
    }

    #[test]
    fn a_refusal_of_the_other_direction_does_not_retry() {
        let auto = AutoTls::default();
        let local = target("127.0.0.1", Tls::Auto);
        let (result, attempts) = run(&auto, &local, |_| Err(refused(TlsRefusal::ServerHasNoTls)));
        assert!(result.is_err());
        assert_eq!(attempts, [Tls::Disabled]);
    }

    #[test]
    fn an_explicit_mode_gets_one_attempt() {
        for tls in [verify(), Tls::Disabled] {
            let auto = AutoTls::default();
            let explicit = target("db.example.test", tls.clone());
            let (result, attempts) = run(&auto, &explicit, |_| {
                Err(refused(TlsRefusal::ServerHasNoTls))
            });
            let error = result.unwrap_err();
            assert_eq!(error.tls_refused, Some(TlsRefusal::ServerHasNoTls));
            assert_eq!(error.fix, Some(Fix::TlsOff));
            assert_eq!(attempts, [tls]);
        }
    }

    #[test]
    fn an_explicit_mode_without_tls_asks_for_tls_when_the_server_needs_it() {
        let auto = AutoTls::default();
        let explicit = target("db.example.test", Tls::Disabled);
        let (result, _) = run(&auto, &explicit, |_| {
            Err(refused(TlsRefusal::ServerNeedsTls))
        });
        assert_eq!(result.unwrap_err().fix, Some(Fix::TlsOn));
    }

    #[test]
    fn a_failure_with_a_fix_keeps_it() {
        let auto = AutoTls::default();
        let local = target("127.0.0.1", Tls::Auto);
        let (result, _) = run(&auto, &local, |_| {
            Err(ConnectError::new("refused")
                .kind(ErrorKind::Connection)
                .fix(Some(Fix::CertificateIssuer)))
        });
        assert_eq!(result.unwrap_err().fix, Some(Fix::CertificateIssuer));
    }

    #[test]
    fn a_failed_retry_keeps_both_messages() {
        let auto = AutoTls::default();
        let local = target("localhost", Tls::Auto);
        let (result, attempts) = run(&auto, &local, |tls| match tls {
            Tls::Disabled => {
                Err(ConnectError::new("no encryption").tls_refused(TlsRefusal::ServerNeedsTls))
            }
            _ => Err(ConnectError::new("unknown CA")),
        });
        let error = result.unwrap_err();
        assert_eq!(
            error.message,
            "Without TLS: no encryption. With TLS: unknown CA"
        );
        assert_eq!(error.tls_refused, None);
        assert_eq!(attempts.len(), 2);
    }
}
