//! Engine-owned multiplayer protocol and game-loop drivers.
//!
//! Games provide only their input, RPC, replicated state/event, handshake, and
//! message payloads. The driver owns the common wire envelope, compatibility
//! validation, input sequencing, RPC delivery, join retry, and snapshot/event
//! plumbing.

mod client;
mod compatibility;
mod protocol;
mod server;

pub use client::GameClientDriver;
pub use compatibility::{CompatibilityManifest, CompatibilityMismatch};
pub use protocol::{
    ClientGameEvent, ClientTimeout, GameNetPacket, GamePacket, ReplicatedEventQueue,
    ServerGameEvent, REJECT_CLOSED, REJECT_FULL,
};
pub use server::GameServerDriver;

pub const DEFAULT_HELLO_INTERVAL_SECONDS: f32 = 0.5;
pub const DEFAULT_RPC_RESEND_INTERVAL_SECONDS: f32 = 0.15;
/// How often a joined client pings the server (matches the Lua session).
pub const DEFAULT_HEARTBEAT_INTERVAL_SECONDS: f32 = 1.0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compatibility_reports_named_gameplay_mismatch() {
        let host = CompatibilityManifest::new(3).with_gameplay_hash("gameplay_bundle", 10);
        let client = CompatibilityManifest::new(3).with_gameplay_hash("gameplay_bundle", 11);
        assert!(matches!(host.mismatch(&client), Some(CompatibilityMismatch::Gameplay { name, .. }) if name == "gameplay_bundle"));
    }

    #[test]
    fn replicated_events_drain_once() {
        let mut events = ReplicatedEventQueue::default();
        events.extend([1, 2]);
        assert_eq!(events.drain(), vec![1, 2]);
        assert!(events.is_empty());
    }

    type Server = GameServerDriver<u32, u8, u32, u8, String, (), (), ()>;
    type Client = GameClientDriver<u32, u8, u32, u8, String, (), (), ()>;

    fn server() -> Server {
        let endpoint = crate::TypedUdpChannel::bind("127.0.0.1:0").unwrap();
        GameServerDriver::new(endpoint, 2, 30.0, CompatibilityManifest::new(1))
    }

    fn client(server: &Server) -> Client {
        let endpoint = crate::TypedUdpChannel::bind("127.0.0.1:0").unwrap();
        let addr = server.multiplayer.session.endpoint.local_addr().unwrap();
        let mut client = GameClientDriver::new(endpoint, addr, 64, CompatibilityManifest::new(1), ());
        client.set_hello_interval(0.01);
        client
    }

    /// Polls both sides until `done` holds; the server accepts every join it
    /// is shown. Returns the client events seen along the way.
    fn pump(server: &mut Server, clients: &mut [&mut Client], mut done: impl FnMut(&Server, &[ClientGameEvent<u32, u8, String, ()>]) -> bool) -> Vec<ClientGameEvent<u32, u8, String, ()>> {
        let mut seen = Vec::new();
        for _ in 0..400 {
            for event in server.poll(0.02) {
                if let ServerGameEvent::JoinRequested { addr, .. } = event {
                    server.accept_with(addr, |_| (None, ()), ());
                }
            }
            for client in clients.iter_mut() {
                seen.extend(client.poll(0.02));
            }
            if done(server, &seen) { return seen; }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        panic!("network test did not settle; saw {seen:?}");
    }

    fn rejected(events: &[ClientGameEvent<u32, u8, String, ()>], reason: &str) -> bool {
        events.iter().any(|event| matches!(event, ClientGameEvent::Rejected(r) if r == reason))
    }

    #[test]
    fn server_rejects_when_full_or_closed() {
        let mut server = server();
        server.set_max_clients(Some(1));
        let mut first = client(&server);
        pump(&mut server, &mut [&mut first], |_, events| events.iter().any(|e| matches!(e, ClientGameEvent::Joined { .. })));
        let mut second = client(&server);
        pump(&mut server, &mut [&mut second], |_, events| rejected(events, REJECT_FULL));
        assert_eq!(server.client_count(), 1);

        server.set_max_clients(None);
        server.set_accepting(false);
        let mut third = client(&server);
        pump(&mut server, &mut [&mut third], |_, events| rejected(events, REJECT_CLOSED));
        assert_eq!(server.client_count(), 1);
    }

    #[test]
    fn heartbeat_keeps_an_idle_server_alive_and_reset_rejoins() {
        let mut server = server();
        let mut player = client(&server);
        player.set_heartbeat_interval(0.02);
        pump(&mut server, &mut [&mut player], |_, events| events.iter().any(|e| matches!(e, ClientGameEvent::Joined { .. })));
        // No snapshots are published, yet pongs keep the link fresh.
        for _ in 0..30 {
            server.poll(0.02);
            player.poll(0.02);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(player.timeout(5.0, 0.1), None);

        // The server forgets the client: its next ping is answered with Reset,
        // and the driver joins again under a fresh id.
        let addr = server.clients().next().unwrap().addr;
        server.remove_client(addr);
        let events = pump(&mut server, &mut [&mut player], |server, events| {
            events.iter().any(|e| matches!(e, ClientGameEvent::Reset)) && server.client_count() == 1
                && events.iter().any(|e| matches!(e, ClientGameEvent::Joined { client_id: 3, .. }))
        });
        assert!(events.iter().position(|e| matches!(e, ClientGameEvent::Reset))
            < events.iter().position(|e| matches!(e, ClientGameEvent::Joined { client_id: 3, .. })));
    }

    #[test]
    fn snapshots_can_be_projected_per_client() {
        let mut server = server();
        let mut a = client(&server);
        let mut b = client(&server);
        pump(&mut server, &mut [&mut a, &mut b], |server, _| server.client_count() == 2);
        // Let both drivers see their Welcome before snapshots go out.
        pump(&mut server, &mut [&mut a, &mut b], |_, _| true);
        for _ in 0..50 { a.poll(0.0); b.poll(0.0); if a.client_id().is_some() && b.client_id().is_some() { break; } std::thread::sleep(std::time::Duration::from_millis(2)); }
        server.queue_event(7);
        server.flush_snapshot_with(|client| vec![client.id as u32 * 10]);
        let mut got = std::collections::HashMap::new();
        for _ in 0..200 {
            for (name, driver) in [("a", &mut a), ("b", &mut b)] {
                for event in driver.poll(0.0) {
                    if let ClientGameEvent::Snapshot(frame) = event {
                        assert_eq!(frame.events, vec![7]);
                        got.insert(name, (driver.client_id().unwrap(), frame.states));
                    }
                }
            }
            if got.len() == 2 { break; }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        for (id, states) in got.values() {
            assert_eq!(states, &vec![*id as u32 * 10]);
        }
        assert_eq!(got.len(), 2);
    }
}
