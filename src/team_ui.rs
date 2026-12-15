//! The Team Create / Multiplayer / Discord window.

use crate::app::{App, Modal};
use crate::files::TextPurpose;
use crate::gfx::*;
use crate::net::Role;
use macroquad::prelude::*;

impl App {
    pub fn draw_team(&mut self) {
        let s = self.s();
        let fs = self.fs();
        let w = (500.0 * s).min(screen_width() - 12.0 * s);
        let h = (760.0 * s).min(screen_height() - 12.0 * s);
        let r = self.modal_box(w, h);
        round_rect(r, 8.0 * s, Theme::menu());
        round_rect_outline(r, 8.0 * s, 1.0, Theme::outline());
        icon(Icon::Collection, vec2(r.x + 22.0 * s, r.y + 22.0 * s), 18.0 * s, hex(0x4fc3a1));
        self.fonts.draw("Team Create & Multiplayer", r.x + 40.0 * s, r.y + 22.0 * s, fs * 1.05, Theme::text());
        let close = Rect::new(r.x + r.w - 40.0 * s, r.y + 6.0 * s, 32.0 * s, 32.0 * s);
        if self.button(close, "X", false) {
            self.modal = Modal::None;
            return;
        }
        let x = r.x + 14.0 * s;
        let tw = r.w - 28.0 * s;
        let rh = if self.mobile || self.ptr.touch { 32.0 } else { 28.0 } * s;
        let gap = 6.0 * s;
        let sc = self.modal_scroll_begin(r, 40.0 * s);
        let y_top = r.y + 46.0 * s;
        let mut y = y_top - sc;

        let lw = 92.0 * s;
        // Account: Discord login (or a guest name).
        if let Some(user) = self.account.user.clone() {
            let ar = 17.0 * s;
            self.draw_avatar(Some(&user), vec2(x + ar, y + ar), ar, hex(crate::account::DISCORD_BLURPLE));
            self.fonts.draw_fit(&user.name, x + ar * 2.0 + 10.0 * s, y + 11.0 * s, fs * 1.05, tw - 160.0 * s, Theme::text());
            self.fonts.draw("Logged in with Discord", x + ar * 2.0 + 10.0 * s, y + 27.0 * s, fs * 0.82, hex(0x8891f2));
            if self.button(Rect::new(x + tw - 90.0 * s, y + 2.0 * s, 90.0 * s, rh), "Log out", false) {
                self.account_logout();
            }
            y += ar * 2.0 + gap * 2.0;
        } else if let Some(url) = self.account.login.as_ref().map(|j| j.url.clone()) {
            let dots = ".".repeat(1 + (get_time() * 2.0) as usize % 3);
            self.fonts.draw_fit(&format!("Approve the login in your browser{dots}"), x, y + rh / 2.0, fs, tw - 190.0 * s, Theme::text());
            if self.button(Rect::new(x + tw - 184.0 * s, y, 96.0 * s, rh), "Copy link", false) {
                crate::clip::copy(&url);
                self.toast("Login link copied - open it in your browser");
            }
            if self.button(Rect::new(x + tw - 84.0 * s, y, 84.0 * s, rh), "Cancel", false) {
                self.account_cancel();
            }
            y += rh + gap * 2.0;
        } else {
            let br = Rect::new(x, y, tw, rh + 6.0 * s);
            round_rect(br, 6.0 * s, if self.hover(br) { hex(0x6b77f5) } else { hex(crate::account::DISCORD_BLURPLE) });
            draw_discord_mark(vec2(br.x + 22.0 * s, br.center().y), 9.0 * s);
            self.fonts.draw_centered("Log in with Discord", br.center().x, br.center().y, fs * 1.05, WHITE);
            if self.click(br) {
                if let Err(e) = self.account_login() {
                    self.toast(e);
                }
            }
            y += br.h + gap;
            self.fonts.draw("or play as guest", x, y + rh / 2.0, fs, Theme::text_dim());
            let name = self.player_name_or_default();
            if self.button(Rect::new(x + lw + 40.0 * s, y, tw - lw - 40.0 * s, rh), &name, false) {
                self.begin_text(TextPurpose::PlayerName, self.player_name.clone());
                return;
            }
            y += rh + gap * 2.0;
        }

        let connected = self.net.is_some();
        if !connected {
            self.caption_line(x, &mut y, "Host - others join your scene");
            let half = (tw - gap) / 2.0;
            if self.button(Rect::new(x, y, half, rh), "Host on Wi-Fi (LAN)", true) {
                match self.net_host(None) {
                    Ok(code) => self.toast(format!("Hosting - invite code {code}")),
                    Err(e) => self.toast(e),
                }
            }
            let relay = self.relay_addr.trim().to_string();
            if self.button(Rect::new(x + half + gap, y, half, rh), "Host via Relay (Internet)", false) {
                if relay.is_empty() {
                    self.toast("Set a relay server address first (below)");
                } else {
                    match self.net_host(Some(relay.clone())) {
                        Ok(code) => self.toast(format!("Hosting - invite code {code}")),
                        Err(e) => self.toast(e),
                    }
                }
            }
            y += rh + gap;
            self.fonts.draw("Relay", x, y + rh / 2.0, fs, Theme::text_dim());
            let shown = if relay.is_empty() { "(none - tap to set host:port)".to_string() } else { relay };
            if self.button(Rect::new(x + lw, y, tw - lw, rh), &shown, false) {
                self.begin_text(TextPurpose::Relay, self.relay_addr.clone());
                return;
            }
            y += rh + gap;
            self.fonts.draw("Login server", x, y + rh / 2.0, fs, Theme::text_dim());
            let ls = self.login_server();
            let shown = if self.account.server.trim().is_empty() {
                if ls.is_empty() { "(uses the relay)".to_string() } else { format!("{ls} (from relay)") }
            } else {
                ls
            };
            if self.button(Rect::new(x + lw, y, tw - lw, rh), &shown, false) {
                self.begin_text(TextPurpose::LoginServer, self.account.server.clone());
                return;
            }
            y += rh + gap;
            let req = self.account.require_login;
            if self.checkbox(Rect::new(x, y, tw, rh), "Only players logged in with Discord can join", req) {
                self.account.require_login = !req;
                self.save_prefs();
            }
            y += rh + gap * 2.0;
            self.caption_line(x, &mut y, "Join - enter the invite code you were sent");
            let jc = self.join_code.clone();
            let shown = if jc.is_empty() { "Enter code...".to_string() } else { jc.clone() };
            let jw = 90.0 * s;
            if self.button(Rect::new(x, y, tw - jw - gap, rh), &shown, false) {
                self.begin_text(TextPurpose::JoinCode, jc.clone());
                return;
            }
            if self.button(Rect::new(x + tw - jw, y, jw, rh), "Join", true) {
                if jc.is_empty() {
                    self.begin_text(TextPurpose::JoinCode, String::new());
                    return;
                }
                self.net_join(&jc);
            }
            y += rh + gap;
            self.fonts.draw_fit("Same Wi-Fi: use the host's code. Internet: both use the same relay.", x, y + 8.0 * s, fs * 0.85, tw, Theme::text_dim());
            y += 22.0 * s;
        } else {
            let (role, status, invite, my_col, ready, host_game, n_peers) = {
                let n = self.net.as_ref().unwrap();
                (n.role, n.status.clone(), n.invite.clone(), n.my_color(), n.ready, n.host_game, n.peers.len())
            };
            draw_circle(x + 6.0 * s, y + rh / 2.0, 5.0 * s, if ready { hex(0x6cc070) } else { hex(0xe0b050) });
            self.fonts.draw_fit(&status, x + 18.0 * s, y + rh / 2.0, fs, tw - 110.0 * s, Theme::text());
            if self.button(Rect::new(x + tw - 90.0 * s, y, 90.0 * s, rh), "Leave", false) {
                self.net_leave();
                return;
            }
            y += rh + gap;
            if !invite.is_empty() {
                self.fonts.draw("Invite code", x, y + rh / 2.0, fs, Theme::text_dim());
                let cw = 70.0 * s;
                let ir = Rect::new(x + lw, y, tw - lw - cw - gap, rh);
                round_rect(ir, 4.0 * s, Theme::field());
                self.fonts.draw_fit(&invite, ir.x + 8.0 * s, ir.center().y, fs * 1.05, ir.w - 16.0 * s, WHITE);
                if self.button(Rect::new(x + tw - cw, y, cw, rh), "Copy", false) {
                    crate::clip::copy(&invite);
                    self.toast("Invite code copied");
                }
                y += rh + gap;
            }
            // People.
            self.caption_line(x, &mut y, &format!("In this session ({})", n_peers + 1));
            let me = self.player_name_or_default();
            let mut people: Vec<(String, Color, bool, Option<crate::account::DiscordUser>)> = vec![(format!("{me} (you)"), my_col, role == Role::Host, self.account.user.clone())];
            if let Some(n) = &self.net {
                for p in &n.peers {
                    people.push((p.name.clone(), crate::net::peer_color(p.id), p.id == 0 || (role == Role::Client && p.id == 1), p.discord.clone()));
                }
            }
            for (name, col, host, discord) in people {
                let c = vec2(x + 11.0 * s, y + 12.0 * s);
                draw_circle(c.x, c.y, 11.0 * s, col);
                self.draw_avatar(discord.as_ref(), c, 9.0 * s, col);
                let label = format!("{name}{}", if host { "  ★ host" } else { "" });
                self.fonts.draw(&label, x + 30.0 * s, y + 12.0 * s, fs, Theme::text());
                let lw2 = self.fonts.width(&label, fs);
                if discord.is_some() {
                    draw_discord_mark(vec2(x + 30.0 * s + lw2 + 14.0 * s, y + 12.0 * s), 7.0 * s);
                } else {
                    self.fonts.draw("guest", x + 30.0 * s + lw2 + 8.0 * s, y + 12.0 * s, fs * 0.8, Theme::text_dim());
                }
                y += 26.0 * s;
            }
            if role == Role::Host {
                let req = self.account.require_login;
                if self.checkbox(Rect::new(x, y, tw, rh), "Only players logged in with Discord can join", req) {
                    self.account.require_login = !req;
                    if self.account.require_login && self.account.key.is_empty() {
                        self.account_fetch_key();
                    }
                    self.save_prefs();
                }
                y += rh;
            }
            y += gap;
            // Game.
            if self.game.is_none() {
                let label = if role == Role::Host {
                    "Play Game with everyone"
                } else if host_game {
                    "Join the running game"
                } else {
                    "Play (host starts the game)"
                };
                let enabled = role == Role::Host || host_game;
                if self.button(Rect::new(x, y, tw, rh), label, enabled) && enabled {
                    self.modal = Modal::None;
                    if role == Role::Host {
                        self.game_start(false);
                    } else {
                        self.game_start(true);
                    }
                    return;
                }
                y += rh + gap;
            }
            // Chat.
            self.caption_line(x, &mut y, "Chat");
            let chat: Vec<(String, String, Color)> = self.net.as_ref().map(|n| n.chat.iter().rev().take(6).rev().map(|c| (c.from.clone(), c.text.clone(), c.color)).collect()).unwrap_or_default();
            let cr = Rect::new(x, y, tw, 6.0 * 20.0 * s + 8.0 * s);
            round_rect(cr, 4.0 * s, Theme::field());
            let mut cy = y + 14.0 * s;
            for (from, text, col) in chat {
                let fw = if from.is_empty() { 0.0 } else { self.fonts.width(&format!("{from}: "), fs * 0.9) };
                if !from.is_empty() {
                    self.fonts.draw(&format!("{from}: "), x + 8.0 * s, cy, fs * 0.9, col);
                }
                self.fonts.draw_fit(&text, x + 8.0 * s + fw, cy, fs * 0.9, tw - 16.0 * s - fw, if from.is_empty() { Theme::text_dim() } else { Theme::text() });
                cy += 20.0 * s;
            }
            y += cr.h + gap;
            if self.button(Rect::new(x, y, tw, rh), "Say something...", false) {
                self.begin_text(TextPurpose::Chat, String::new());
                return;
            }
            y += rh + gap * 2.0;
        }

        // Discord.
        self.caption_line(x, &mut y, "Discord");
        self.fonts.draw("Webhook", x, y + rh / 2.0, fs, Theme::text_dim());
        let hook = self.discord_webhook.clone();
        let shown = if hook.is_empty() {
            "(tap to paste a channel webhook URL)".to_string()
        } else {
            let tail: String = hook.chars().rev().take(6).collect::<Vec<_>>().into_iter().rev().collect();
            format!("discord.com/api/webhooks/…{tail}")
        };
        if self.button(Rect::new(x + lw, y, tw - lw, rh), &shown, false) {
            self.begin_text(TextPurpose::Webhook, hook.clone());
            return;
        }
        y += rh + gap;
        let half = (tw - gap) / 2.0;
        let have_invite = self.net.as_ref().map_or(false, |n| !n.invite.is_empty());
        if self.button(Rect::new(x, y, half, rh), "Post invite to Discord", have_invite) {
            if have_invite {
                let t = self.discord_invite_text();
                self.discord_post(t);
            } else {
                self.toast("Host a session first, then post the invite");
            }
        }
        if self.button(Rect::new(x + half + gap, y, half, rh), "Copy invite for Discord", false) {
            if have_invite {
                let t = self.discord_invite_text();
                crate::clip::copy(&t);
                self.toast("Copied - paste it in any Discord chat");
            } else {
                self.toast("Host a session first");
            }
        }
        y += rh + gap;
        let ann = self.discord_announce;
        if self.checkbox(Rect::new(x, y, tw, rh), "Announce winners and new sessions on Discord", ann) {
            self.discord_announce = !ann;
            self.save_prefs();
        }
        y += rh + gap;
        self.fonts.draw_fit("Discord: Server Settings → Integrations → Webhooks → New Webhook → Copy URL", x, y + 8.0 * s, fs * 0.82, tw, Theme::text_dim());
        y += 24.0 * s;
        self.modal_scroll_end(y - (y_top - sc) + 10.0 * s);
    }

    fn caption_line(&mut self, x: f32, y: &mut f32, text: &str) {
        let s = self.s();
        self.fonts.draw(text, x, *y + 9.0 * s, self.fs() * 0.9, Theme::active());
        *y += 22.0 * s;
    }
}

/// A small Discord-style badge (a rounded blurple "controller" face).
fn draw_discord_mark(c: Vec2, r: f32) {
    round_rect(Rect::new(c.x - r, c.y - r * 0.75, r * 2.0, r * 1.5), r * 0.6, hex(crate::account::DISCORD_BLURPLE));
    draw_circle(c.x - r * 0.38, c.y, r * 0.2, WHITE);
    draw_circle(c.x + r * 0.38, c.y, r * 0.2, WHITE);
}
