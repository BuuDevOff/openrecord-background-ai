//! The built program, spoken to over its pipes as OpenRecord does.

mod common;
#[path = "common/tiny_model.rs"]
mod tiny_model;

use std::io::Read;
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use common::{at, scene, PERSON};
use openrecord_plugin_kit::protocol::{
    read_frame, write_frame, write_frame_with, Call, HostMessage, Outcome, PluginMessage,
};

const SIZE: (usize, usize) = (320, 180);

struct Host {
    folder: PathBuf,
    child: Child,
    input: Option<ChildStdin>,
    output: ChildStdout,
    notified: Vec<String>,
    seq: u64,
}

impl Host {
    /// Start the program in a folder of its own holding `files`, with an
    /// empty environment as OpenRecord does.
    fn start(name: &str, files: &[(&str, &[u8])], granted: &[&str]) -> Self {
        let folder =
            std::env::temp_dir().join(format!("or-bg-program-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        for (name, data) in files {
            std::fs::write(folder.join(name), data).unwrap();
        }
        let mut child = Command::new(env!("CARGO_BIN_EXE_background-ai"))
            .current_dir(&folder)
            .env_clear()
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let mut host = Self {
            folder,
            input: child.stdin.take(),
            output: child.stdout.take().unwrap(),
            child,
            notified: Vec::new(),
            seq: 0,
        };
        host.send(&HostMessage::Hello {
            protocol: 1,
            host_api: "0.1.3".into(),
            plugin_id: "studio.openrecord.background-ai".into(),
            granted: granted.iter().map(|&name| name.into()).collect(),
        });
        let welcome = host.read();
        let PluginMessage::Welcome {
            plugin_id,
            plugin_version,
            ..
        } = welcome
        else {
            panic!("{welcome:?}");
        };
        // What `plugin.json` says: OpenRecord stops a plugin that differs.
        let manifest: serde_json::Value =
            serde_json::from_str(include_str!("../plugin.json")).unwrap();
        assert_eq!(manifest["id"], plugin_id);
        assert_eq!(manifest["plugin_version"], plugin_version);
        host
    }

    fn send(&mut self, message: &HostMessage) {
        write_frame(self.input.as_mut().unwrap(), message).unwrap();
    }

    /// The next message, requests answered on the way.
    fn read(&mut self) -> PluginMessage {
        loop {
            match read_frame(&mut self.output).unwrap().expect("it ended") {
                PluginMessage::Request { id, call } => {
                    let Call::Notify { text } = call else {
                        panic!("{call:?}");
                    };
                    assert!(openrecord_plugin_kit::protocol::is_text(&text));
                    self.notified.push(text);
                    let outcome = Outcome::Done;
                    self.send(&HostMessage::Reply { id, outcome });
                }
                message => return message,
            }
        }
    }

    fn filter(&mut self, mut rgba: Vec<u8>) -> Vec<u8> {
        self.seq += 1;
        let message = HostMessage::FilterFrame {
            seq: self.seq,
            instance: 7,
            time_us: self.seq * 33_333,
            width: SIZE.0 as u32,
            height: SIZE.1 as u32,
            bytes: rgba.len() as u32,
        };
        write_frame_with(self.input.as_mut().unwrap(), &message, &rgba).unwrap();
        let answer = self.read();
        let PluginMessage::FilteredFrame { seq, bytes } = answer else {
            panic!("{answer:?}");
        };
        assert_eq!((seq, bytes as usize), (self.seq, rgba.len()));
        self.output.read_exact(&mut rgba).unwrap();
        rgba
    }

    /// A heartbeat: all that came before it is dealt with.
    fn ping(&mut self) {
        self.seq += 1;
        self.send(&HostMessage::Ping { seq: self.seq });
        assert_eq!(self.read(), PluginMessage::Pong { seq: self.seq });
    }

    fn stop(mut self) {
        self.send(&HostMessage::Shutdown {});
        assert_eq!(self.read(), PluginMessage::Goodbye {});
        assert!(self.child.wait().unwrap().success());
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

#[test]
fn as_it_is_installed_it_finds_the_drawn_person() {
    let settings: &[u8] = br##"{"background": "color", "color": "#0a141e"}"##;
    let files = [("settings.json", settings)];
    let mut host = Host::start("own", &files, &["video-filter", "notify"]);
    let drawn = image::open("tests/reference/drawn.png").unwrap();
    let size = (SIZE.0 as u32, SIZE.1 as u32);
    let drawn = drawn.resize_exact(size.0, size.1, image::imageops::FilterType::Triangle);
    let drawn = drawn.into_rgba8().into_raw();
    let filtered = host.filter(drawn.clone());
    // The face and the shirt stay, the shelves and the window go.
    for (x, y) in [(160, 70), (160, 165)] {
        assert_eq!(at(&filtered, SIZE.0, x, y), at(&drawn, SIZE.0, x, y));
    }
    for (x, y) in [(260, 60), (60, 60), (10, 170)] {
        assert_eq!(at(&filtered, SIZE.0, x, y), [10, 20, 30, 255]);
    }
    assert!(host.notified.is_empty(), "{:?}", host.notified);
    let license = std::fs::read_to_string(host.folder.join("MODEL-LICENSE.txt")).unwrap();
    assert!(license.contains("Google") && license.contains("Apache License"));
    host.stop();
}

#[test]
fn with_half_a_model_the_picture_stays_and_the_user_is_told_once() {
    let files: [(&str, &[u8]); 1] = [("model.onnx", b"a model without its description")];
    let mut host = Host::start("half", &files, &["video-filter", "notify"]);
    for _ in 0..3 {
        let picture = scene(SIZE, (0.5, 0.5));
        assert_eq!(host.filter(picture.clone()), picture);
    }
    host.ping();
    assert_eq!(host.notified.len(), 1, "{:?}", host.notified);
    let text = &host.notified[0];
    assert!(text.contains("a model without model.json") && text.contains("un modèle sans"));
    host.stop();
}

#[test]
fn with_a_model_of_the_users_the_background_goes_and_the_settings_are_followed() {
    let onnx = tiny_model::onnx(192, 192, false);
    let description = tiny_model::description(192, 192, false);
    let files: [(&str, &[u8]); 3] = [
        ("model.onnx", &onnx),
        ("model.json", description.as_bytes()),
        (
            "settings.json",
            br##"{"background": "color", "color": "#0a141e"}"##,
        ),
    ];
    let mut host = Host::start("whole", &files, &["video-filter", "notify"]);
    let filtered = host.filter(scene(SIZE, (0.3, 0.5)));
    assert_eq!(at(&filtered, SIZE.0, 96, 90), PERSON);
    assert_eq!(at(&filtered, SIZE.0, 300, 90), [10, 20, 30, 255]);
    let other = br#"{"background": "transparent", "mood": "blue"}"#;
    std::fs::write(host.folder.join("settings.json"), other).unwrap();
    // The first answers the heartbeat before it looks at the file.
    host.ping();
    host.ping();
    let filtered = host.filter(scene(SIZE, (0.3, 0.5)));
    assert_eq!(at(&filtered, SIZE.0, 96, 90), PERSON);
    assert_eq!(at(&filtered, SIZE.0, 300, 90)[3], 0);
    assert_eq!(host.notified.len(), 1, "{:?}", host.notified);
    assert!(host.notified[0].ends_with("mood"));
    host.send(&HostMessage::EndFilter { instance: 7 });
    host.ping();
    host.stop();
}

#[test]
fn it_ends_when_openrecord_is_gone() {
    let files: [(&str, &[u8]); 1] = [("model.onnx", b"half")];
    let mut host = Host::start("gone", &files, &["video-filter"]);
    // Without the right to notify, it logs.
    host.filter(scene(SIZE, (0.5, 0.5)));
    assert!(
        matches!(host.read(), PluginMessage::Log { text } if text.contains("without model.json"))
    );
    drop(host.input.take());
    assert!(host.child.wait().unwrap().success());
}
