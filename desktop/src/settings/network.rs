//! Quem alcança o servidor deste app: só este computador, ou a rede em que ele está.
use super::{Event, Panel, Section, described, fact, header, row, signed_out, status, unreadable};
use crate::client::Client;
use crate::copy::settings::network as copy;
use crate::widgets::field_error;
use gpui_kit::component::Disableable as _;
use gpui_kit::component::switch::Switch;
use gpui_kit::*;
use std::net::{IpAddr, Ipv4Addr, UdpSocket};
use watchpile_server::api::{self, NetworkLock};

pub struct Network {
    client: Client,
    known: Option<api::Network>,
    /// O que se acabou de escolher, enquanto o servidor não respondeu.
    wanted: Option<bool>,
    failed: bool,
    broken: bool,
}

/// O endereço deste computador na rede. Ligar um socket UDP não manda nada: só faz o
/// sistema escolher por onde sairia.
fn own_address() -> Option<IpAddr> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    socket.connect((Ipv4Addr::new(192, 0, 2, 1), 9)).ok()?;
    let address = socket.local_addr().ok()?.ip();
    (!address.is_loopback() && !address.is_unspecified()).then_some(address)
}

/// O que se digita no outro aparelho. Ouvindo em toda a rede, o servidor não sabe por
/// qual endereço se chega a ele.
fn reachable_at(host: &str, port: &str, own: Option<IpAddr>) -> String {
    match (host, own) {
        ("0.0.0.0" | "::", Some(own)) => format!("http://{own}:{port}"),
        ("0.0.0.0" | "::", None) => copy::unknown(port),
        (host, _) if host.contains(':') => format!("http://[{host}]:{port}"),
        (host, _) => format!("http://{host}:{port}"),
    }
}

impl Network {
    pub fn new(client: Client) -> Self {
        Self {
            client,
            known: None,
            wanted: None,
            failed: false,
            broken: false,
        }
    }

    fn allow(&mut self, on: bool, cx: &mut Context<Self>) {
        (self.wanted, self.failed) = (Some(on), false);
        let client = self.client.clone();
        let saving = cx.background_spawn(async move { client.allow_remote(on) });
        cx.spawn(async move |this, cx| {
            let answer = saving.await;
            this.update(cx, |this, cx| {
                this.wanted = None;
                match answer {
                    Ok(known) => this.known = Some(known),
                    Err(failure) => {
                        this.failed = true;
                        signed_out(&failure, cx);
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }
}

impl EventEmitter<Event> for Network {}

impl Panel for Network {
    fn load(&mut self, cx: &mut Context<Self>) {
        (self.broken, self.failed) = (false, false);
        let client = self.client.clone();
        let asking = cx.background_spawn(async move { client.network() });
        cx.spawn(async move |this, cx| {
            let answer = asking.await;
            this.update(cx, |this, cx| {
                match answer {
                    Ok(known) => this.known = Some(known),
                    Err(failure) => {
                        this.broken = true;
                        signed_out(&failure, cx);
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }
}

impl Render for Network {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let page = div().child(header(Section::Network, copy::BODY, cx));
        if self.broken {
            return page.child(unreadable(cx));
        }
        let Some(known) = &self.known else {
            return page;
        };
        let locked = matches!(known.lock, Some(NetworkLock::SetByEnvironment));
        let switch = Switch::new("allow-remote")
            .accessibility_label(copy::ALLOW)
            .checked(self.wanted.unwrap_or(known.intended_allows_remote))
            .disabled(known.lock.is_some() || self.wanted.is_some())
            .on_click(cx.listener(|this, on: &bool, _, cx| this.allow(*on, cx)));
        let about = described(copy::ALLOW, copy::ALLOW_BODY, cx)
            .children(locked.then(|| status("locked", copy::BY_ENVIRONMENT, cx)))
            .children(
                known
                    .restart_pending
                    .then(|| status("restart", copy::RESTART, cx)),
            )
            .children(
                self.failed
                    .then(|| field_error("not-saved", copy::FAILED, cx)),
            );
        page.child(row(about, switch).pb_4())
            .children(known.allows_remote.then(|| {
                fact(
                    copy::ADDRESS,
                    reachable_at(&known.host, self.client.port(), own_address()),
                    Some(copy::ADDRESS_BODY),
                    false,
                    cx,
                )
            }))
    }
}

#[cfg(test)]
mod tests {
    use super::{copy, reachable_at};

    #[test]
    fn says_the_address_another_device_can_use() {
        let own = Some("192.168.0.7".parse().unwrap());
        let at = |host, own| reachable_at(host, "3210", own);
        assert_eq!(at("0.0.0.0", own), "http://192.168.0.7:3210");
        assert_eq!(at("10.0.0.2", own), "http://10.0.0.2:3210");
        assert_eq!(at("fd00::1", own), "http://[fd00::1]:3210");
        assert_eq!(at("0.0.0.0", None), copy::unknown("3210"));
    }
}
