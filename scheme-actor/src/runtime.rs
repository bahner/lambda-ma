//! Runtime-crossing primitives: messaging and explicit state persistence
//! (ma-scheme-v1.md §9-§10), wired to the reference runtime host functions.

#[cfg(target_arch = "wasm32")]
mod host {
    use extism_pdk::*;

    #[host_fn]
    extern "ExtismHost" {
        fn ma_send(input: Vec<u8>) -> Vec<u8>;
        fn ma_reply(input: Vec<u8>) -> Vec<u8>;
        fn ma_set_state(input: Vec<u8>) -> Vec<u8>;
        fn ma_set_behaviour(input: Vec<u8>) -> Vec<u8>;
        fn ma_random_bytes(input: Vec<u8>) -> Vec<u8>;
        fn ma_sign(input: Vec<u8>) -> Vec<u8>;
        fn ma_verify(input: Vec<u8>) -> Vec<u8>;
    }

    pub fn send(input: &[u8]) -> Result<(), String> {
        unsafe { ma_send(input.to_vec()) }
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    pub fn reply(input: &[u8]) -> Result<(), String> {
        unsafe { ma_reply(input.to_vec()) }
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    pub fn set_state(input: &[u8]) -> Result<(), String> {
        unsafe { ma_set_state(input.to_vec()) }
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    pub fn set_behaviour(input: &str) -> Result<(), String> {
        unsafe { ma_set_behaviour(input.as_bytes().to_vec()) }
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    pub fn random_bytes(len: usize) -> Result<Vec<u8>, String> {
        unsafe { ma_random_bytes(len.to_string().into_bytes()) }.map_err(|e| e.to_string())
    }

    pub fn sign(input: &[u8]) -> Result<Vec<u8>, String> {
        unsafe { ma_sign(input.to_vec()) }.map_err(|e| e.to_string())
    }

    pub fn verify(input: &[u8]) -> Result<Vec<u8>, String> {
        unsafe { ma_verify(input.to_vec()) }.map_err(|e| e.to_string())
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod host {
    pub fn send(_input: &[u8]) -> Result<(), String> {
        Err("ma_send is only available compiled to wasm32 (no host to call natively)".to_string())
    }

    pub fn reply(_input: &[u8]) -> Result<(), String> {
        Err("ma_reply is only available compiled to wasm32 (no host to call natively)".to_string())
    }

    pub fn set_state(_input: &[u8]) -> Result<(), String> {
        Err(
            "ma_set_state is only available compiled to wasm32 (no host to call natively)"
                .to_string(),
        )
    }

    pub fn set_behaviour(_input: &str) -> Result<(), String> {
        Err(
            "ma_set_behaviour is only available compiled to wasm32 (no host to call natively)"
                .to_string(),
        )
    }

    pub fn random_bytes(_len: usize) -> Result<Vec<u8>, String> {
        Err(
            "ma_random_bytes is only available compiled to wasm32 (no host to call natively)"
                .to_string(),
        )
    }

    pub fn sign(_input: &[u8]) -> Result<Vec<u8>, String> {
        Err("ma_sign is only available compiled to wasm32 (no host to call natively)".to_string())
    }

    pub fn verify(_input: &[u8]) -> Result<Vec<u8>, String> {
        Err("ma_verify is only available compiled to wasm32 (no host to call natively)".to_string())
    }
}

use std::rc::Rc;

use ciborium::Value as Cbor;

use crate::env::Env;
use crate::value::{EvalError, EvalResult, Value};

const CONTENT_TYPE_TERM: &str = "application/vnd.ma.term";

/// Register runtime-crossing primitives into `env`.
pub fn install(env: &Rc<Env>) {
    env.define(Rc::from("ma-send!"), Value::Builtin("ma-send!", b_ma_send));
    env.define(
        Rc::from("ma-send-as!"),
        Value::Builtin("ma-send-as!", b_ma_send_as),
    );
    env.define(
        Rc::from("ma-reply!"),
        Value::Builtin("ma-reply!", b_ma_reply),
    );
    env.define(
        Rc::from("ma-reply-as!"),
        Value::Builtin("ma-reply-as!", b_ma_reply_as),
    );
    env.define(
        Rc::from("ma-save-state!"),
        Value::Builtin("ma-save-state!", b_ma_save_state),
    );
    env.define(
        Rc::from("ma-set-behaviour!"),
        Value::Builtin("ma-set-behaviour!", b_ma_set_behaviour),
    );
    env.define(
        Rc::from("ma-random"),
        Value::Builtin("ma-random", b_ma_random),
    );
    env.define(Rc::from("sign"), Value::Builtin("sign", b_sign));
    env.define(Rc::from("verify"), Value::Builtin("verify", b_verify));
}

pub fn reply_to(msg: &crate::msg::MsgRecord, term: &Value) -> EvalResult<()> {
    reply_to_as(msg, term, None)
}

fn reply_to_as(msg: &crate::msg::MsgRecord, term: &Value, sender: Option<&str>) -> EvalResult<()> {
    let input = encode_reply_request(msg, term, sender)?;
    host::reply(&input).map_err(|e| EvalError::new(format!("ma-reply!: {e}")))
}

pub fn set_behaviour_reference(reference: &str) -> EvalResult<()> {
    host::set_behaviour(reference).map_err(|e| EvalError::new(format!("ma-set-behaviour!: {e}")))
}

fn b_ma_random(args: &[Value]) -> EvalResult<Value> {
    crate::builtins::bounded_random("ma-random", args, || {
        let bytes =
            host::random_bytes(8).map_err(|error| EvalError::new(format!("ma-random: {error}")))?;
        let bytes: [u8; 8] = bytes.try_into().map_err(|bytes: Vec<u8>| {
            EvalError::new(format!(
                "ma-random: host returned {} bytes, expected 8",
                bytes.len()
            ))
        })?;
        Ok(u64::from_be_bytes(bytes))
    })
}

fn b_sign(args: &[Value]) -> EvalResult<Value> {
    let [value] = args else {
        return Err(EvalError::new(format!(
            "sign: expected exactly 1 argument, got {}",
            args.len()
        )));
    };
    let input = match value {
        Value::Bytes(bytes) => bytes.clone(),
        other => crate::cbor::encode(other)?,
    };
    host::sign(&input)
        .map(Value::Bytes)
        .map_err(|error| EvalError::new(format!("sign: {error}")))
}

fn b_verify(args: &[Value]) -> EvalResult<Value> {
    let [value] = args else {
        return Err(EvalError::new(format!(
            "verify: expected exactly 1 argument, got {}",
            args.len()
        )));
    };
    let Value::Bytes(bytes) = value else {
        return Err(EvalError::new(format!(
            "verify: expected a signed byte string, found {}",
            value.type_name()
        )));
    };
    let response =
        host::verify(bytes).map_err(|error| EvalError::new(format!("verify: {error}")))?;
    crate::cbor::decode(&response)
}

fn b_ma_send(args: &[Value]) -> EvalResult<Value> {
    let [target, term] = args else {
        return Err(EvalError::new(format!(
            "ma-send!: expected exactly 2 arguments (target term), got {}",
            args.len()
        )));
    };
    let Value::Str(target) = target else {
        return Err(EvalError::new(format!(
            "ma-send!: target must be a string, found {}",
            target.type_name()
        )));
    };

    let input = encode_send_envelope(target, term, None)?;
    host::send(&input).map_err(|e| EvalError::new(format!("ma-send!: {e}")))?;
    Ok(Value::Nil)
}

fn b_ma_send_as(args: &[Value]) -> EvalResult<Value> {
    let [target, term, sender] = args else {
        return Err(EvalError::new(format!(
            "ma-send-as!: expected exactly 3 arguments (target term sender), got {}",
            args.len()
        )));
    };
    let Value::Str(target) = target else {
        return Err(EvalError::new(format!(
            "ma-send-as!: target must be a string, found {}",
            target.type_name()
        )));
    };
    let sender = as_non_empty_string("ma-send-as!", "sender", sender)?;
    let input = encode_send_envelope(target, term, Some(&sender))?;
    host::send(&input).map_err(|e| EvalError::new(format!("ma-send-as!: {e}")))?;
    Ok(Value::Nil)
}

fn b_ma_reply(args: &[Value]) -> EvalResult<Value> {
    let [msg, term] = args else {
        return Err(EvalError::new(format!(
            "ma-reply!: expected exactly 2 arguments (msg term), got {}",
            args.len()
        )));
    };
    let Value::Msg(msg) = msg else {
        return Err(EvalError::new(format!(
            "ma-reply!: first argument must be a msg record, found {}",
            msg.type_name()
        )));
    };

    reply_to(msg, term)?;
    Ok(Value::Nil)
}

fn b_ma_reply_as(args: &[Value]) -> EvalResult<Value> {
    let [msg, term, sender] = args else {
        return Err(EvalError::new(format!(
            "ma-reply-as!: expected exactly 3 arguments (msg term sender), got {}",
            args.len()
        )));
    };
    let Value::Msg(msg) = msg else {
        return Err(EvalError::new(format!(
            "ma-reply-as!: first argument must be a msg record, found {}",
            msg.type_name()
        )));
    };
    let sender = as_non_empty_string("ma-reply-as!", "sender", sender)?;
    reply_to_as(msg, term, Some(&sender))?;
    Ok(Value::Nil)
}

fn as_non_empty_string(name: &str, argname: &str, value: &Value) -> EvalResult<String> {
    match value {
        Value::Str(text) if !text.is_empty() => Ok(text.to_string()),
        other => Err(EvalError::new(format!(
            "{name}: {argname} must be a non-empty string, found {}",
            other.type_name()
        ))),
    }
}

fn b_ma_save_state(args: &[Value]) -> EvalResult<Value> {
    if !args.is_empty() {
        return Err(EvalError::new(format!(
            "ma-save-state!: expected exactly 0 arguments, got {}",
            args.len()
        )));
    }

    let state = crate::state::dump_to_cbor()?;
    host::set_state(&state).map_err(|e| EvalError::new(format!("ma-save-state!: {e}")))?;
    Ok(Value::Nil)
}

fn b_ma_set_behaviour(args: &[Value]) -> EvalResult<Value> {
    let [reference] = args else {
        return Err(EvalError::new(format!(
            "ma-set-behaviour!: expected exactly 1 argument, got {}",
            args.len()
        )));
    };
    let Value::Str(reference) = reference else {
        return Err(EvalError::new(format!(
            "ma-set-behaviour!: reference must be a string, found {}",
            reference.type_name()
        )));
    };

    set_behaviour_reference(reference)?;
    Ok(Value::Nil)
}

fn encode_send_envelope(target: &str, term: &Value, sender: Option<&str>) -> EvalResult<Vec<u8>> {
    let content = crate::cbor::encode(term)?;
    let mut entries = vec![
        (Cbor::Text("to".to_string()), Cbor::Text(target.to_string())),
        (
            Cbor::Text("content_type".to_string()),
            Cbor::Text(CONTENT_TYPE_TERM.to_string()),
        ),
        (Cbor::Text("content".to_string()), Cbor::Bytes(content)),
        (Cbor::Text("reply_to".to_string()), Cbor::Null),
    ];
    if let Some(sender) = sender {
        entries.push((
            Cbor::Text("sender".to_string()),
            Cbor::Text(sender.to_string()),
        ));
    }
    encode_cbor(&Cbor::Map(entries))
}

fn encode_reply_request(
    msg: &crate::msg::MsgRecord,
    term: &Value,
    sender: Option<&str>,
) -> EvalResult<Vec<u8>> {
    let content = crate::cbor::encode(term)?;
    let mut entries = vec![
        (
            Cbor::Text("msg".to_string()),
            Cbor::Map(vec![
                (Cbor::Text("id".to_string()), Cbor::Text(msg.id.clone())),
                (Cbor::Text("from".to_string()), Cbor::Text(msg.from.clone())),
            ]),
        ),
        (
            Cbor::Text("content_type".to_string()),
            Cbor::Text(CONTENT_TYPE_TERM.to_string()),
        ),
        (Cbor::Text("content".to_string()), Cbor::Bytes(content)),
    ];
    if let Some(sender) = sender {
        entries.push((
            Cbor::Text("sender".to_string()),
            Cbor::Text(sender.to_string()),
        ));
    }
    encode_cbor(&Cbor::Map(entries))
}

fn encode_cbor(value: &Cbor) -> EvalResult<Vec<u8>> {
    let mut out = Vec::new();
    ciborium::ser::into_writer(value, &mut out)
        .map_err(|e| EvalError::new(format!("runtime primitive CBOR encode error: {e}")))?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map_get<'a>(map: &'a [(Cbor, Cbor)], key: &str) -> Option<&'a Cbor> {
        map.iter().find_map(|(k, v)| match k {
            Cbor::Text(s) if s == key => Some(v),
            _ => None,
        })
    }

    fn decode(bytes: &[u8]) -> Cbor {
        ciborium::de::from_reader(bytes).unwrap()
    }

    fn sample_msg() -> crate::msg::MsgRecord {
        crate::msg::MsgRecord {
            id: "msg-1".to_string(),
            from: "did:ma:alice".to_string(),
            to: "did:ma:bob#room".to_string(),
            created_at: 0,
            exp: 0,
            reply_to: None,
            msg_type: "application/vnd.ma.rpc.request".to_string(),
            content_type: CONTENT_TYPE_TERM.to_string(),
            content: Value::symbol(":ping"),
        }
    }

    #[test]
    fn ma_random_fails_closed_without_wasm_host() {
        let error = b_ma_random(&[Value::Int(10)]).unwrap_err();
        assert!(error
            .to_string()
            .contains("ma_random_bytes is only available compiled to wasm32"));
    }

    #[test]
    fn sign_fails_closed_without_wasm_host() {
        let error = b_sign(&[Value::str("hello")]).unwrap_err();
        assert!(error
            .to_string()
            .contains("ma_sign is only available compiled to wasm32"));
    }

    #[test]
    fn verify_requires_a_signed_byte_string() {
        let error = b_verify(&[Value::str("not bytes")]).unwrap_err();
        assert!(error.to_string().contains("expected a signed byte string"));
    }

    #[test]
    fn send_envelope_matches_runtime_shape() {
        let bytes = encode_send_envelope("did:ma:bob#room", &Value::symbol(":wave"), None).unwrap();
        let Cbor::Map(map) = decode(&bytes) else {
            panic!("expected map");
        };
        assert_eq!(
            map_get(&map, "to"),
            Some(&Cbor::Text("did:ma:bob#room".to_string()))
        );
        assert_eq!(
            map_get(&map, "content_type"),
            Some(&Cbor::Text(CONTENT_TYPE_TERM.to_string()))
        );
        assert_eq!(map_get(&map, "reply_to"), Some(&Cbor::Null));
        assert_eq!(map_get(&map, "message_type"), None);
        let Some(Cbor::Bytes(content)) = map_get(&map, "content") else {
            panic!("missing content bytes");
        };
        assert_eq!(
            crate::cbor::decode(content).unwrap(),
            Value::symbol(":wave")
        );
    }

    #[test]
    fn send_envelope_with_sender_carries_sender_fragment() {
        let bytes =
            encode_send_envelope("did:ma:bob#room", &Value::symbol(":wave"), Some("gold-7"))
                .unwrap();
        let Cbor::Map(map) = decode(&bytes) else {
            panic!("expected map");
        };
        assert_eq!(
            map_get(&map, "sender"),
            Some(&Cbor::Text("gold-7".to_string()))
        );
    }

    #[test]
    fn reply_request_uses_minimal_msg_ref() {
        let bytes = encode_reply_request(
            &sample_msg(),
            &Value::list(vec![Value::symbol(":ok")]),
            None,
        )
        .unwrap();
        let Cbor::Map(map) = decode(&bytes) else {
            panic!("expected map");
        };
        let Some(Cbor::Map(msg)) = map_get(&map, "msg") else {
            panic!("missing msg map");
        };
        assert_eq!(map_get(msg, "id"), Some(&Cbor::Text("msg-1".to_string())));
        assert_eq!(
            map_get(msg, "from"),
            Some(&Cbor::Text("did:ma:alice".to_string()))
        );
        assert_eq!(map_get(msg, "to"), None);
        assert_eq!(
            map_get(&map, "content_type"),
            Some(&Cbor::Text(CONTENT_TYPE_TERM.to_string()))
        );
        assert_eq!(map_get(&map, "sender"), None);
    }

    #[test]
    fn reply_request_with_sender_carries_sender_fragment() {
        let bytes =
            encode_reply_request(&sample_msg(), &Value::symbol(":ok"), Some("gold-7")).unwrap();
        let Cbor::Map(map) = decode(&bytes) else {
            panic!("expected map");
        };
        assert_eq!(
            map_get(&map, "sender"),
            Some(&Cbor::Text("gold-7".to_string()))
        );
    }

    #[test]
    fn send_as_and_reply_as_validate_their_sender() {
        let env = Env::new_root();
        crate::state::install(&env);
        install(&env);

        let err =
            crate::eval_all("(ma-send-as! \"did:ma:bob#room\" :ping \"\")", &env).unwrap_err();
        assert!(
            err.0.contains("sender must be a non-empty string"),
            "{}",
            err.0
        );
        let err = crate::eval_all("(ma-send-as! \"did:ma:bob#room\" :ping)", &env).unwrap_err();
        assert!(err.0.contains("expected exactly 3 arguments"), "{}", err.0);
        let err = crate::eval_all("(ma-reply-as! 42 :pong \"gold-7\")", &env).unwrap_err();
        assert!(
            err.0.contains("first argument must be a msg record"),
            "{}",
            err.0
        );
    }

    #[test]
    fn native_builtins_reach_host_boundary_after_validation() {
        let env = Env::new_root();
        crate::state::install(&env);
        install(&env);

        let err = crate::eval_all("(ma-send! \"did:ma:bob#room\" :ping)", &env).unwrap_err();
        assert!(err.0.contains("ma_send is only available"), "{}", err.0);

        crate::eval_all("(set-prop! \"hp\" 10)", &env).unwrap();
        let err = crate::eval_all("(ma-save-state!)", &env).unwrap_err();
        assert!(
            err.0.contains("ma_set_state is only available"),
            "{}",
            err.0
        );
    }

    #[test]
    fn reply_requires_msg_record() {
        let env = Env::new_root();
        install(&env);
        let err = crate::eval_all("(ma-reply! 42 :pong)", &env).unwrap_err();
        assert!(
            err.0.contains("first argument must be a msg record"),
            "{}",
            err.0
        );
    }
}
