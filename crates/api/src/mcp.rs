//! A Model Context Protocol server that drives the studio through its HTTP API.

use serde_json::Value;

/// The studio's API as the MCP server reaches it.
pub trait Remote {
    /// Performs a call and returns the status and JSON answer.
    ///
    /// # Complexity
    /// O(n) in the sizes of request and answer.
    fn call(&mut self, method: &str, path: &str, body: &Value) -> Result<(u16, Value), String>;
    /// Waits before asking again.
    ///
    /// # Complexity
    /// O(1).
    fn pause(&mut self);
}

/// Answers one JSON-RPC message; notifications get no answer.
///
/// # Complexity
/// O(p) API calls while a generation is awaited, otherwise O(1).
pub fn respond(_message: &str, _remote: &mut impl Remote) -> Option<Value> {
    None
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;

    use serde_json::json;

    use super::*;

    #[derive(Default)]
    struct Fake {
        answers: VecDeque<(u16, Value)>,
        calls: Vec<(String, String, Value)>,
    }

    impl Remote for Fake {
        fn call(&mut self, method: &str, path: &str, body: &Value) -> Result<(u16, Value), String> {
            self.calls.push((method.into(), path.into(), body.clone()));
            self.answers
                .pop_front()
                .ok_or_else(|| "studio is not running".to_owned())
        }
        fn pause(&mut self) {}
    }

    fn ask(remote: &mut Fake, method: &str, params: Value) -> Value {
        let message = json!({"jsonrpc":"2.0","id":7,"method":method,"params":params});
        let answer = respond(&message.to_string(), remote).unwrap();
        assert_eq!(answer["id"], 7);
        answer
    }

    #[test]
    fn introduces_itself_and_lists_its_tools() {
        let mut remote = Fake::default();
        let hello = ask(
            &mut remote,
            "initialize",
            json!({"protocolVersion":"2025-06-18"}),
        );
        assert_eq!(hello["result"]["protocolVersion"], "2025-06-18");
        assert!(hello["result"]["capabilities"]["tools"].is_object());
        let listed = ask(&mut remote, "tools/list", json!({}));
        let names: Vec<_> = listed["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, ["generate_image", "get_job", "cancel_job"]);
    }

    #[test]
    fn stays_quiet_on_notifications() {
        let message = r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#;
        assert_eq!(respond(message, &mut Fake::default()), None);
    }

    #[test]
    fn reports_protocol_errors() {
        let unknown = ask(&mut Fake::default(), "resources/list", json!({}));
        assert_eq!(unknown["error"]["code"], -32601);
        let garbage = respond("{", &mut Fake::default()).unwrap();
        assert_eq!(garbage["error"]["code"], -32700);
    }

    #[test]
    fn waits_for_the_image_and_returns_where_it_is() {
        let mut remote = Fake {
            answers: [
                (201, json!({"id": 3})),
                (200, json!({"id":3,"state":"sampling"})),
                (
                    200,
                    json!({"id":3,"state":"done","image_path":"/o/image-3.png"}),
                ),
            ]
            .into(),
            ..Fake::default()
        };
        let answer = ask(
            &mut remote,
            "tools/call",
            json!({"name":"generate_image","arguments":{"prompt":"kopi"}}),
        );
        assert_eq!(answer["result"]["isError"], false);
        let text = answer["result"]["content"][0]["text"].as_str().unwrap();
        assert!(text.contains("/o/image-3.png"), "{text}");
        assert_eq!(remote.calls[0].2["prompt"], "kopi");
        assert_eq!(remote.calls.len(), 3);
    }

    #[test]
    fn tells_the_model_why_a_generation_failed() {
        for answers in [
            vec![(400, json!({"error":"the prompt is empty"}))],
            vec![
                (201, json!({"id":1})),
                (200, json!({"id":1,"state":"failed:download"})),
            ],
            Vec::new(),
        ] {
            let mut remote = Fake {
                answers: answers.into(),
                ..Fake::default()
            };
            let answer = ask(
                &mut remote,
                "tools/call",
                json!({"name":"generate_image","arguments":{"prompt":"a"}}),
            );
            assert_eq!(answer["result"]["isError"], true, "{answer}");
        }
    }
}
