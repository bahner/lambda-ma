//! Integration tests for actor behaviours not exercised by the inline unit tests.
//!
//! Each test builds a fresh actor environment through the public crate API,
//! exercises one or more message verbs, and asserts on the resulting prop
//! state or reply terms.

use std::collections::HashMap;
use std::rc::Rc;

use ma_scheme_actor::value::Value;
use ma_scheme_actor::{eval_all, new_root_env};

// ── Shared helpers ────────────────────────────────────────────────────────

fn empty_state_cbor() -> Vec<u8> {
    let mut bytes = Vec::new();
    ciborium::ser::into_writer(&ciborium::Value::Map(Vec::new()), &mut bytes).unwrap();
    bytes
}

fn make_config(runtime: &str, self_did: &str) -> HashMap<String, String> {
    let mut m = HashMap::new();
    m.insert("runtime".to_string(), runtime.to_string());
    m.insert("self".to_string(), self_did.to_string());
    m
}

fn sample_msg(from: &str, to: &str, content: Value) -> Value {
    Value::Msg(Rc::new(ma_scheme_actor::msg::MsgRecord {
        id: "test-msg".to_string(),
        from: from.to_string(),
        to: to.to_string(),
        created_at: 0,
        exp: 0,
        reply_to: None,
        msg_type: "application/vnd.ma.rpc.request".to_string(),
        content_type: "application/vnd.ma.term".to_string(),
        content,
    }))
}

fn sample_msg_at(from: &str, to: &str, content: Value, created_at: i64) -> Value {
    Value::Msg(Rc::new(ma_scheme_actor::msg::MsgRecord {
        id: "test-msg".to_string(),
        from: from.to_string(),
        to: to.to_string(),
        created_at,
        exp: 0,
        reply_to: None,
        msg_type: "application/vnd.ma.rpc.request".to_string(),
        content_type: "application/vnd.ma.term".to_string(),
        content,
    }))
}

fn rpc_msg(from: &str, to: &str, verb: &str) -> Value {
    sample_msg(from, to, Value::symbol(verb))
}

fn room_env() -> Rc<ma_scheme_actor::env::Env> {
    ma_scheme_actor::state::load_from_cbor(&empty_state_cbor()).unwrap();
    let env = new_root_env();
    ma_scheme_actor::state::install(&env);
    ma_scheme_actor::msg::install(&env);
    eval_all(include_str!("../stdlib.ma"), &env).unwrap();
    eval_all(include_str!("../actor.ma"), &env).unwrap();
    eval_all(include_str!("../state.ma"), &env).unwrap();
    eval_all(include_str!("../node.ma"), &env).unwrap();
    eval_all(include_str!("../../actors/room.ma"), &env).unwrap();
    // Recording stubs: capture sends and replies into numbered props.
    eval_all(
        r#"
        (define (ma-send! target term)
          (inc-prop! "sent-count" 1)
          (set-prop! (string-append "sent-target:" (number->string (get-prop "sent-count"))) target)
          (set-prop! (string-append "sent-term:" (number->string (get-prop "sent-count"))) term))
        (define (ma-reply! msg term)
          (inc-prop! "reply-count" 1)
          (set-prop! (string-append "reply-term:" (number->string (get-prop "reply-count"))) term))
        (define (ma-save-state!) #f)
        (define mock-signer #f)
        (define (sign value)
          (cbor-encode (make-map "mock-issuer"
                                 (if mock-signer mock-signer (ma-get-config-key "self"))
                                 "mock-data" value)))
        (define (verify signed)
          (let ((outer (cbor-decode signed)))
            (if (and (map? outer)
                     (map-has-key? outer "mock-issuer")
                     (map-has-key? outer "mock-data"))
                (make-map "issuer" (map-ref outer "mock-issuer")
                          "data" (cbor-encode (map-ref outer "mock-data")))
                #f)))
        (define (ma-random n) 42)
        (define (ma-create-actor kind behaviour init fragment)
          (inc-prop! "created-count" 1)
          (let ((n (number->string (get-prop "created-count"))))
            (set-prop! (string-append "created-kind:" n) kind)
            (set-prop! (string-append "created-fragment:" n) fragment)
            (set-prop! (string-append "created-behaviour:" n) behaviour)
            (set-prop! (string-append "created-init:" n) init))
          (string-append "did:ma:runtime#" fragment))
        (define (test-agent-claim! actor nick)
          (remember-child!
            (make-map "actor" actor
                      "kind" "agent"
                      "protocol" "/ma/agent/0.0.1"
                      "parent" (canonical-actor (self))
                      "name" nick
                      "nick" nick
                      "description" "A test agent.")))
        (define (test-thing-claim! actor nick)
          (remember-child!
            (make-map "actor" actor
                      "kind" "thing"
                      "protocol" "/ma/thing/0.0.1"
                      "parent" (canonical-actor (self))
                      "name" nick
                      "nick" nick
                      "description" "A test thing.")))
        (define (test-did-presence! did ctx)
          (remember-child!
            (map-set
              (map-set
                (map-set ctx "actor" did)
                "kind" "agent")
              "protocol" "/ma/agent/0.0.1")))
        "#,
        &env,
    )
    .unwrap();
    env
}

fn exit_env() -> Rc<ma_scheme_actor::env::Env> {
    ma_scheme_actor::state::load_from_cbor(&empty_state_cbor()).unwrap();
    let env = new_root_env();
    ma_scheme_actor::state::install(&env);
    ma_scheme_actor::msg::install(&env);
    eval_all(include_str!("../stdlib.ma"), &env).unwrap();
    eval_all(include_str!("../actor.ma"), &env).unwrap();
    eval_all(include_str!("../state.ma"), &env).unwrap();
    eval_all(include_str!("../node.ma"), &env).unwrap();
    eval_all(include_str!("../../actors/passage.ma"), &env).unwrap();
    eval_all(
        r#"
        (define (ma-send! target term)
          (inc-prop! "sent-count" 1)
          (set-prop! (string-append "sent-target:" (number->string (get-prop "sent-count"))) target)
          (set-prop! (string-append "sent-term:" (number->string (get-prop "sent-count"))) term))
        (define (ma-reply! msg term)
          (inc-prop! "reply-count" 1)
          (set-prop! (string-append "reply-term:" (number->string (get-prop "reply-count"))) term))
        (define (ma-save-state!) #f)
        (define mock-signer #f)
        (define (sign value)
          (cbor-encode (make-map "mock-issuer"
                                 (if mock-signer mock-signer (ma-get-config-key "self"))
                                 "mock-data" value)))
        (define (verify signed)
          (let ((outer (cbor-decode signed)))
            (if (and (map? outer)
                     (map-has-key? outer "mock-issuer")
                     (map-has-key? outer "mock-data"))
                (make-map "issuer" (map-ref outer "mock-issuer")
                          "data" (cbor-encode (map-ref outer "mock-data")))
                #f)))
        (define (ma-random n) 42)
        (define (ma-end) (set-prop! "ended" "yes"))
        "#,
        &env,
    )
    .unwrap();
    env
}

fn agent_env() -> Rc<ma_scheme_actor::env::Env> {
    ma_scheme_actor::state::load_from_cbor(&empty_state_cbor()).unwrap();
    let env = new_root_env();
    ma_scheme_actor::state::install(&env);
    ma_scheme_actor::msg::install(&env);
    eval_all(include_str!("../stdlib.ma"), &env).unwrap();
    eval_all(include_str!("../actor.ma"), &env).unwrap();
    eval_all(include_str!("../state.ma"), &env).unwrap();
    eval_all(include_str!("../node.ma"), &env).unwrap();
    eval_all(include_str!("../../actors/agent.ma"), &env).unwrap();
    eval_all(
        r#"
        (define (ma-send! target term)
          (inc-prop! "sent-count" 1)
          (set-prop! (string-append "sent-target:" (number->string (get-prop "sent-count"))) target)
          (set-prop! (string-append "sent-term:" (number->string (get-prop "sent-count"))) term))
        (define (ma-reply! msg term)
          (inc-prop! "reply-count" 1)
          (set-prop! (string-append "reply-term:" (number->string (get-prop "reply-count"))) term))
        (define (ma-save-state!) #f)
        (define (ma-random n) 42)
        (define mock-signer #f)
        (define (sign value)
          (cbor-encode (make-map "mock-issuer"
                                 (if mock-signer mock-signer (ma-get-config-key "self"))
                                 "mock-data" value)))
        (define (verify signed)
          (let ((outer (cbor-decode signed)))
            (if (and (map? outer)
                     (map-has-key? outer "mock-issuer")
                     (map-has-key? outer "mock-data"))
                (make-map "issuer" (map-ref outer "mock-issuer")
                          "data" (cbor-encode (map-ref outer "mock-data")))
                #f)))
        "#,
        &env,
    )
    .unwrap();
    env
}

fn stdlib_env() -> Rc<ma_scheme_actor::env::Env> {
    ma_scheme_actor::state::load_from_cbor(&empty_state_cbor()).unwrap();
    let env = new_root_env();
    eval_all(include_str!("../stdlib.ma"), &env).unwrap();
    env
}

fn eval_str(src: &str, env: &Rc<ma_scheme_actor::env::Env>) -> String {
    match eval_all(src, env).unwrap() {
        Value::Str(s) => s.to_string(),
        other => panic!("expected string, got {other}"),
    }
}

fn eval_bool(src: &str, env: &Rc<ma_scheme_actor::env::Env>) -> bool {
    match eval_all(src, env).unwrap() {
        Value::Bool(b) => b,
        other => panic!("expected bool, got {other}"),
    }
}

fn eval_int(src: &str, env: &Rc<ma_scheme_actor::env::Env>) -> i64 {
    match eval_all(src, env).unwrap() {
        Value::Int(i) => i,
        other => panic!("expected int, got {other}"),
    }
}

// ── Room `:help` ──────────────────────────────────────────────────────────

#[test]
fn room_help_contains_room_name_and_key_commands() {
    let env = room_env();
    ma_scheme_actor::state::set_config(make_config("did:ma:runtime", "did:ma:runtime#lounge"));
    eval_all(r#"(set-prop! "name" "The Lounge")"#, &env).unwrap();

    env.define(
        Rc::from("msg"),
        rpc_msg("did:ma:alice", "did:ma:runtime#lounge", ":test"),
    );
    eval_all("((find-method :help) '() msg)", &env).unwrap();

    // reply is [:ok "text..."] — extract and validate the text
    let text = eval_str("(car (cdr (get-prop \"reply-term:1\")))", &env);
    assert!(
        text.contains("The Lounge"),
        "help text should include the room name"
    );
    assert!(text.contains(":look"), "help text should list ':look'");
    assert!(text.contains(":say"), "help text should list ':say'");
    assert!(text.contains(":exits?"), "help text should list ':exits?'");
    assert!(text.contains(":dig"), "help text should list ':dig'");
}

// ── Room `:prop` ──────────────────────────────────────────────────────────

#[test]
fn room_prop_owner_can_set_and_reset_text_properties() {
    let env = room_env();
    ma_scheme_actor::state::set_config(make_config("did:ma:runtime", "did:ma:runtime#room"));
    eval_all(r#"(set-prop! "owner" "did:ma:owner")"#, &env).unwrap();

    // Set a prop.
    env.define(
        Rc::from("msg"),
        sample_msg(
            "did:ma:owner",
            "did:ma:runtime#room",
            Value::list(vec![
                Value::symbol(":prop"),
                Value::str("name"),
                Value::str("Grand Hall"),
            ]),
        ),
    );
    eval_all("(on-message msg)", &env).unwrap();

    assert_eq!(
        eval_all("(get-prop \"reply-term:1\")", &env).unwrap(),
        Value::symbol(":ok")
    );
    // Verify the prop was set: node-name reflects it.
    assert_eq!(eval_str("(get-prop \"name\")", &env), "Grand Hall");

    // Reset the prop (no value args).
    env.define(
        Rc::from("msg2"),
        sample_msg(
            "did:ma:owner",
            "did:ma:runtime#room",
            Value::list(vec![Value::symbol(":prop"), Value::str("name")]),
        ),
    );
    eval_all("(on-message msg2)", &env).unwrap();

    assert_eq!(
        eval_all("(get-prop \"reply-term:2\")", &env).unwrap(),
        Value::symbol(":ok")
    );
    // set-node-prop! with "" calls del-prop! so the key is absent, not set to ""
    assert_eq!(
        eval_all("(get-prop \"name\")", &env).unwrap(),
        Value::Bool(false)
    );
}

#[test]
fn room_prop_rejects_non_owner_and_missing_key() {
    let env = room_env();
    ma_scheme_actor::state::set_config(make_config("did:ma:runtime", "did:ma:runtime#room"));
    eval_all(r#"(set-prop! "owner" "did:ma:owner")"#, &env).unwrap();

    // Non-owner is rejected.
    env.define(
        Rc::from("msg"),
        sample_msg(
            "did:ma:stranger",
            "did:ma:runtime#room",
            Value::list(vec![
                Value::symbol(":prop"),
                Value::str("name"),
                Value::str("Stolen"),
            ]),
        ),
    );
    eval_all("(on-message msg)", &env).unwrap();

    assert_eq!(
        eval_all("(car (get-prop \"reply-term:1\"))", &env).unwrap(),
        Value::symbol(":error")
    );

    // Missing key is rejected.
    env.define(
        Rc::from("msg2"),
        sample_msg(
            "did:ma:owner",
            "did:ma:runtime#room",
            Value::list(vec![Value::symbol(":prop")]),
        ),
    );
    eval_all("(on-message msg2)", &env).unwrap();

    assert_eq!(
        eval_all("(car (get-prop \"reply-term:2\"))", &env).unwrap(),
        Value::symbol(":error")
    );
}

#[test]
fn room_prop_unowned_rejects_any_caller() {
    let env = room_env();
    ma_scheme_actor::state::set_config(make_config("did:ma:runtime", "did:ma:runtime#room"));

    // A room has no editable text until it has an owner: unlike a general node,
    // an unowned room refuses `:prop` outright, so it must be claimed first.
    env.define(
        Rc::from("msg"),
        sample_msg(
            "did:ma:stranger",
            "did:ma:runtime#room",
            Value::list(vec![
                Value::symbol(":prop"),
                Value::str("visible"),
                Value::str("false"),
            ]),
        ),
    );
    eval_all("(on-message msg)", &env).unwrap();

    assert_eq!(
        eval_all("(car (get-prop \"reply-term:1\"))", &env).unwrap(),
        Value::symbol(":error")
    );
    assert_eq!(
        eval_all("(get-prop \"visible\")", &env).unwrap(),
        Value::Bool(false)
    );
}

// ── Room `:emote` ─────────────────────────────────────────────────────────

#[test]
fn room_emote_broadcasts_typed_event_and_acknowledges() {
    let env = room_env();
    ma_scheme_actor::state::set_config(make_config("did:ma:runtime", "did:ma:runtime#room"));
    eval_all(
        r#"
        (test-did-presence! "did:ma:bob"
          (make-map "did" "did:ma:bob"
                    "parent" "did:ma:runtime#room"
                    "name" "Bob"
                    "nick" "Bob"
                    "description" "A visitor."
                    "rev" 1))
        "#,
        &env,
    )
    .unwrap();

    env.define(
        Rc::from("msg"),
        sample_msg(
            "did:ma:bob",
            "did:ma:runtime#room",
            Value::list(vec![
                Value::symbol(":emote"),
                Value::str("waves"),
                Value::str("hello"),
            ]),
        ),
    );
    eval_all("(on-message msg)", &env).unwrap();

    // Emote is broadcast to occupants as an :event envelope.
    assert_eq!(eval_int("(get-prop \"sent-count\")", &env), 1);
    assert_eq!(eval_str("(get-prop \"sent-target:1\")", &env), "did:ma:bob");
    assert_eq!(
        eval_all("(car (get-prop \"sent-term:1\"))", &env).unwrap(),
        Value::symbol(":event")
    );
    assert_eq!(
        eval_all("(car (cdr (get-prop \"sent-term:1\")))", &env).unwrap(),
        Value::symbol(":emote")
    );
    assert_eq!(
        eval_str("(car (cdr (cdr (cdr (get-prop \"sent-term:1\")))))", &env),
        "waves hello"
    );
    // Reply is :ok.
    assert_eq!(
        eval_all("(get-prop \"reply-term:1\")", &env).unwrap(),
        Value::symbol(":ok")
    );
}

#[test]
fn room_direct_did_entry_enables_say_and_emote() {
    let env = room_env();
    ma_scheme_actor::state::set_config(make_config("did:ma:runtime", "did:ma:runtime#room"));

    env.define(
        Rc::from("enter_msg"),
        rpc_msg("did:ma:alice", "did:ma:runtime#room", ":enter"),
    );
    eval_all("(on-message enter_msg)", &env).unwrap();

    assert_eq!(
        eval_str("(ctx-text (child-ctx \"did:ma:alice\") \"actor\")", &env),
        "did:ma:alice"
    );
    assert_eq!(
        eval_all("(car (get-prop \"reply-term:1\"))", &env).unwrap(),
        Value::symbol(":ok")
    );

    env.define(
        Rc::from("say_msg"),
        sample_msg(
            "did:ma:alice",
            "did:ma:runtime#room",
            Value::list(vec![Value::symbol(":say"), Value::str("hello")]),
        ),
    );
    eval_all("(on-message say_msg)", &env).unwrap();

    assert_eq!(eval_int("(get-prop \"sent-count\")", &env), 3);
    assert_eq!(
        eval_all("(car (get-prop \"sent-term:3\"))", &env).unwrap(),
        Value::symbol(":event")
    );
    assert_eq!(
        eval_all("(car (cdr (get-prop \"sent-term:3\")))", &env).unwrap(),
        Value::symbol(":say")
    );
    assert_eq!(
        eval_str("(car (cdr (cdr (cdr (get-prop \"sent-term:3\")))))", &env),
        "hello"
    );

    env.define(
        Rc::from("emote_msg"),
        sample_msg(
            "did:ma:alice",
            "did:ma:runtime#room",
            Value::list(vec![Value::symbol(":emote"), Value::str("dances")]),
        ),
    );
    eval_all("(on-message emote_msg)", &env).unwrap();

    assert_eq!(eval_int("(get-prop \"sent-count\")", &env), 4);
    assert_eq!(
        eval_all("(car (get-prop \"sent-term:4\"))", &env).unwrap(),
        Value::symbol(":event")
    );
    assert_eq!(
        eval_all("(car (cdr (get-prop \"sent-term:4\")))", &env).unwrap(),
        Value::symbol(":emote")
    );
    assert_eq!(
        eval_str("(car (cdr (cdr (cdr (get-prop \"sent-term:4\")))))", &env),
        "dances"
    );
    assert_eq!(
        eval_all("(get-prop \"reply-term:3\")", &env).unwrap(),
        Value::symbol(":ok")
    );
}

#[test]
fn room_enriches_child_speech_for_every_present_actor() {
    let env = room_env();
    ma_scheme_actor::state::set_config(make_config("did:ma:runtime", "did:ma:runtime#room"));
    eval_all(
        r#"
        (test-did-presence! "did:ma:alice"
          (make-map "did" "did:ma:alice"
                    "parent" "did:ma:runtime#room"
                    "name" "Alice"
                    "nick" "Alice"
                    "description" "A visitor."
                    "rev" 1))
        (test-agent-claim! "did:ma:runtime#duckie" "Duckie")
        "#,
        &env,
    )
    .unwrap();

    env.define(
        Rc::from("say_msg"),
        sample_msg(
            "did:ma:runtime#duckie",
            "did:ma:runtime#room",
            Value::list(vec![Value::symbol(":say"), Value::str("quack")]),
        ),
    );
    eval_all("(on-message say_msg)", &env).unwrap();

    // The duckie's speech reaches every present actor: Alice and the duckie itself.
    assert_eq!(
        eval_str("(get-prop \"sent-target:1\")", &env),
        "did:ma:alice"
    );
    assert_eq!(
        eval_all("(car (get-prop \"sent-term:1\"))", &env).unwrap(),
        Value::symbol(":event")
    );
    assert_eq!(
        eval_all("(car (cdr (get-prop \"sent-term:1\")))", &env).unwrap(),
        Value::symbol(":say")
    );
    assert_eq!(
        eval_str(
            "(ctx-text (car (cdr (cdr (get-prop \"sent-term:1\")))) \"actor\")",
            &env
        ),
        "did:ma:runtime#duckie"
    );
    assert_eq!(
        eval_str("(car (cdr (cdr (cdr (get-prop \"sent-term:1\")))))", &env),
        "quack"
    );
    assert_eq!(
        eval_str("(get-prop \"sent-target:2\")", &env),
        "did:ma:runtime#duckie"
    );
    assert_eq!(
        eval_all("(car (get-prop \"sent-term:2\"))", &env).unwrap(),
        Value::symbol(":event")
    );
    assert_eq!(
        eval_all("(car (cdr (get-prop \"sent-term:2\")))", &env).unwrap(),
        Value::symbol(":say")
    );

    env.define(
        Rc::from("emote_msg"),
        sample_msg(
            "did:ma:runtime#duckie",
            "did:ma:runtime#room",
            Value::list(vec![Value::symbol(":emote"), Value::str("dances")]),
        ),
    );
    eval_all("(on-message emote_msg)", &env).unwrap();

    assert_eq!(
        eval_str("(get-prop \"sent-target:3\")", &env),
        "did:ma:alice"
    );
    assert_eq!(
        eval_all("(car (get-prop \"sent-term:3\"))", &env).unwrap(),
        Value::symbol(":event")
    );
    assert_eq!(
        eval_all("(car (cdr (get-prop \"sent-term:3\")))", &env).unwrap(),
        Value::symbol(":emote")
    );
    assert_eq!(
        eval_str(
            "(ctx-text (car (cdr (cdr (get-prop \"sent-term:3\")))) \"actor\")",
            &env
        ),
        "did:ma:runtime#duckie"
    );
    assert_eq!(
        eval_str("(car (cdr (cdr (cdr (get-prop \"sent-term:3\")))))", &env),
        "dances"
    );
    assert_eq!(
        eval_str("(get-prop \"sent-target:4\")", &env),
        "did:ma:runtime#duckie"
    );
    assert_eq!(
        eval_all("(car (get-prop \"sent-term:4\"))", &env).unwrap(),
        Value::symbol(":event")
    );
    assert_eq!(
        eval_all("(car (cdr (get-prop \"sent-term:4\")))", &env).unwrap(),
        Value::symbol(":emote")
    );
}

#[test]
fn room_emote_fails_for_speaker_without_event_ctx() {
    let env = room_env();
    ma_scheme_actor::state::set_config(make_config("did:ma:runtime", "did:ma:runtime#room"));

    env.define(
        Rc::from("msg"),
        sample_msg(
            "did:ma:unknown",
            "did:ma:runtime#room",
            Value::list(vec![Value::symbol(":emote"), Value::str("vanishes")]),
        ),
    );
    eval_all("(on-message msg)", &env).unwrap();

    assert_eq!(
        eval_all("(car (get-prop \"reply-term:1\"))", &env).unwrap(),
        Value::symbol(":error")
    );
}

// ── Room `:narrate` ───────────────────────────────────────────────────────

#[test]
fn room_narrate_requires_owner_and_broadcasts() {
    let env = room_env();
    ma_scheme_actor::state::set_config(make_config("did:ma:runtime", "did:ma:runtime#room"));
    eval_all(
        r#"
        (set-prop! "owner" "did:ma:alice")
        (test-did-presence! "did:ma:bob"
          (make-map "did" "did:ma:bob"
                    "parent" "did:ma:runtime#room"
                    "name" "Bob"
                    "nick" "Bob"
                    "description" "A visitor."
                    "rev" 1))
        "#,
        &env,
    )
    .unwrap();

    // A non-owner is refused before anything is broadcast.
    env.define(
        Rc::from("msg"),
        sample_msg(
            "did:ma:bob",
            "did:ma:runtime#room",
            Value::list(vec![
                Value::symbol(":narrate"),
                Value::str("a cat"),
                Value::str("walks"),
                Value::str("past"),
            ]),
        ),
    );
    eval_all("(on-message msg)", &env).unwrap();

    assert_eq!(
        eval_all("(get-prop \"sent-count\")", &env).unwrap(),
        Value::Bool(false)
    );
    assert_eq!(
        eval_all("(car (get-prop \"reply-term:1\"))", &env).unwrap(),
        Value::symbol(":error")
    );

    // The owner's narration is broadcast subject-less to every child.
    env.define(
        Rc::from("narrate_msg"),
        sample_msg(
            "did:ma:alice",
            "did:ma:runtime#room",
            Value::list(vec![
                Value::symbol(":narrate"),
                Value::str("a cat"),
                Value::str("walks"),
                Value::str("past"),
                Value::str("the"),
                Value::str("doorway"),
            ]),
        ),
    );
    eval_all("(on-message narrate_msg)", &env).unwrap();

    assert_eq!(eval_int("(get-prop \"sent-count\")", &env), 1);
    assert_eq!(eval_str("(get-prop \"sent-target:1\")", &env), "did:ma:bob");
    assert_eq!(
        eval_all("(car (get-prop \"sent-term:1\"))", &env).unwrap(),
        Value::symbol(":event")
    );
    assert_eq!(
        eval_all("(car (cdr (get-prop \"sent-term:1\")))", &env).unwrap(),
        Value::symbol(":narrate")
    );
    // The event is subject-less: just the verb and the joined text.
    assert_eq!(
        eval_str("(car (cdr (cdr (get-prop \"sent-term:1\"))))", &env),
        "a cat walks past the doorway"
    );
    // Reply is :ok.
    assert_eq!(
        eval_all("(get-prop \"reply-term:2\")", &env).unwrap(),
        Value::symbol(":ok")
    );
}

#[test]
fn room_narrate_to_targets_one_child() {
    let env = room_env();
    ma_scheme_actor::state::set_config(make_config("did:ma:runtime", "did:ma:runtime#room"));
    eval_all(
        r#"
        (set-prop! "owner" "did:ma:alice")
        (test-did-presence! "did:ma:bob"
          (make-map "did" "did:ma:bob"
                    "parent" "did:ma:runtime#room"
                    "name" "Bob"
                    "nick" "Bob"
                    "description" "A visitor."
                    "rev" 1))
        (test-agent-claim! "did:ma:runtime#duckie" "Duckie")
        "#,
        &env,
    )
    .unwrap();

    env.define(
        Rc::from("msg"),
        sample_msg(
            "did:ma:alice",
            "did:ma:runtime#room",
            Value::list(vec![
                Value::symbol(":narrate-to"),
                Value::str("did:ma:bob"),
                Value::str("you"),
                Value::str("hear"),
                Value::str("a"),
                Value::str("creak"),
            ]),
        ),
    );
    eval_all("(on-message msg)", &env).unwrap();

    // Exactly one send, to the target only, with the subject-less :event :narrate.
    assert_eq!(eval_int("(get-prop \"sent-count\")", &env), 1);
    assert_eq!(eval_str("(get-prop \"sent-target:1\")", &env), "did:ma:bob");
    assert_eq!(
        eval_all("(get-prop \"sent-term:1\")", &env).unwrap(),
        Value::list(vec![
            Value::symbol(":event"),
            Value::symbol(":narrate"),
            Value::str("you hear a creak")
        ])
    );
    assert_eq!(
        eval_all("(get-prop \"reply-term:1\")", &env).unwrap(),
        Value::symbol(":ok")
    );
}

#[test]
fn room_narrate_accepts_only_designated_trigger() {
    let env = room_env();
    ma_scheme_actor::state::set_config(make_config("did:ma:runtime", "did:ma:runtime#room"));
    eval_all(
        r#"
        (set-prop! "owner" "did:ma:alice")
        (set-prop! "trigger" "did:ma:runtime#trigger")
        (test-agent-claim! "did:ma:runtime#trigger" "Trigger")
        (test-agent-claim! "did:ma:runtime#impostor" "Impostor")
        "#,
        &env,
    )
    .unwrap();

    // A forged trigger-kind child that is not the designated one is refused.
    env.define(
        Rc::from("bad_msg"),
        sample_msg(
            "did:ma:runtime#impostor",
            "did:ma:runtime#room",
            Value::list(vec![Value::symbol(":narrate"), Value::str("fake")]),
        ),
    );
    eval_all("(on-message bad_msg)", &env).unwrap();
    assert_eq!(
        eval_all("(car (get-prop \"reply-term:1\"))", &env).unwrap(),
        Value::symbol(":error")
    );

    // The designated trigger may narrate (broadcast to both children).
    env.define(
        Rc::from("msg"),
        sample_msg(
            "did:ma:runtime#trigger",
            "did:ma:runtime#room",
            Value::list(vec![
                Value::symbol(":narrate"),
                Value::str("the cat walks past"),
            ]),
        ),
    );
    eval_all("(on-message msg)", &env).unwrap();
    assert_eq!(eval_int("(get-prop \"sent-count\")", &env), 2);
    assert_eq!(
        eval_all("(get-prop \"sent-term:1\")", &env).unwrap(),
        Value::list(vec![
            Value::symbol(":event"),
            Value::symbol(":narrate"),
            Value::str("the cat walks past")
        ])
    );
    assert_eq!(
        eval_all("(get-prop \"reply-term:2\")", &env).unwrap(),
        Value::symbol(":ok")
    );
}

#[test]
fn room_narrate_accepts_scheduler() {
    let env = room_env();
    ma_scheme_actor::state::set_config(make_config("did:ma:runtime", "did:ma:runtime#room"));
    eval_all(r#"(set-prop! "owner" "did:ma:alice")"#, &env).unwrap();

    // The runtime scheduler may narrate (time-based narration); no children, no sends.
    env.define(
        Rc::from("msg"),
        sample_msg(
            "did:ma:runtime#scheduler",
            "did:ma:runtime#room",
            Value::list(vec![
                Value::symbol(":narrate"),
                Value::str("the wind howls"),
            ]),
        ),
    );
    eval_all("(on-message msg)", &env).unwrap();
    assert_eq!(
        eval_all("(get-prop \"sent-count\")", &env).unwrap(),
        Value::Bool(false)
    );
    assert_eq!(
        eval_all("(get-prop \"reply-term:1\")", &env).unwrap(),
        Value::symbol(":ok")
    );
}

#[test]
fn room_trigger_reports_designated_trigger() {
    let env = room_env();
    ma_scheme_actor::state::set_config(make_config("did:ma:runtime", "did:ma:runtime#room"));
    eval_all(r#"(set-prop! "trigger" "did:ma:runtime#trigger")"#, &env).unwrap();

    env.define(
        Rc::from("msg"),
        sample_msg(
            "did:ma:bob",
            "did:ma:runtime#room",
            Value::symbol(":trigger?"),
        ),
    );
    eval_all("(on-message msg)", &env).unwrap();
    assert_eq!(
        eval_all("(get-prop \"reply-term:1\")", &env).unwrap(),
        Value::list(vec![
            Value::symbol(":ok"),
            Value::str("did:ma:runtime#trigger")
        ])
    );
}

#[test]
fn room_admits_trigger_child_but_hides_it_from_movable_views() {
    let env = room_env();
    ma_scheme_actor::state::set_config(make_config("did:ma:runtime", "did:ma:runtime#room"));

    // A trigger is a room-bound sensor: the room admits it as a child (so it
    // receives broadcasts and can be designated via the `trigger` prop), but
    // it must stay invisible to who?/occupants?/things?/exits?, which derive
    // from movable-children.
    let content = eval_all(
        r#"(list :parent
               (make-map "actor" "did:ma:runtime#trigger"
                         "did" "did:ma:runtime#trigger"
                         "kind" "trigger"
                         "protocol" "/ma/trigger/0.0.1"
                         "parent" "did:ma:runtime#room"
                         "name" "staircase-trigger"
                         "nick" "staircase-trigger"
                         "description" "A test trigger."))"#,
        &env,
    )
    .unwrap();
    env.define(
        Rc::from("msg"),
        sample_msg("did:ma:runtime#trigger", "did:ma:runtime#room", content),
    );
    eval_all("(on-message msg)", &env).unwrap();
    assert!(has_child(&env, "did:ma:runtime#trigger"));
    assert_eq!(
        eval_all("(get-prop \"reply-term:1\")", &env).unwrap(),
        Value::symbol(":ok")
    );
    // Admitted, but not a movable child — invisible to the room's views.
    assert_eq!(
        eval_all("(movable-kind? \"trigger\")", &env).unwrap(),
        Value::Bool(false)
    );
}

#[test]
fn room_hides_invisible_children_from_views() {
    let env = room_env();
    ma_scheme_actor::state::set_config(make_config("did:ma:runtime", "did:ma:runtime#room"));

    // A normal thing is visible; one with `visible: "false"` stays a room
    // child (broadcasts and direct RPCs still reach it) but drops out of
    // every presentation view.
    eval_all(r#"(test-thing-claim! "did:ma:runtime#lamp" "lamp")"#, &env).unwrap();
    eval_all(
        r#"(remember-child! (make-map "actor" "did:ma:runtime#hidden-lamp"
                                      "kind" "thing"
                                      "protocol" "/ma/thing/0.0.1"
                                      "parent" "did:ma:runtime#room"
                                      "name" "hidden-lamp"
                                      "nick" "hidden-lamp"
                                      "description" "A hidden lamp."
                                      "visible" "false"))"#,
        &env,
    )
    .unwrap();

    assert_eq!(
        eval_all(r#"(member-string? "lamp" (thing-token-names))"#, &env).unwrap(),
        Value::Bool(true)
    );
    assert_eq!(
        eval_all(
            r#"(member-string? "hidden-lamp" (thing-token-names))"#,
            &env
        )
        .unwrap(),
        Value::Bool(false)
    );
    // Still a child — the room's broadcasts and direct RPCs reach it.
    assert!(has_child(&env, "did:ma:runtime#hidden-lamp"));
}

// ── Hidden children are never published ───────────────────────────────────

#[test]
fn room_ctx_publishes_only_visible_children() {
    let env = room_env();
    ma_scheme_actor::state::set_config(make_config("did:ma:runtime", "did:ma:runtime#room"));

    eval_all(r#"(test-thing-claim! "did:ma:runtime#lamp" "lamp")"#, &env).unwrap();
    eval_all(
        r#"(remember-child! (make-map "actor" "did:ma:runtime#hidden-coin"
                                      "kind" "thing"
                                      "protocol" "/ma/thing/0.0.1"
                                      "parent" "did:ma:runtime#room"
                                      "name" "hidden-coin"
                                      "nick" "hidden-coin"
                                      "description" "A hidden coin."
                                      "visible" "false"))"#,
        &env,
    )
    .unwrap();

    // The authoritative children map keeps both; only the published :look
    // children map excludes the hidden child.
    assert!(has_child(&env, "did:ma:runtime#lamp"));
    assert!(has_child(&env, "did:ma:runtime#hidden-coin"));
    assert!(eval_bool(
        r#"(map-has-key? (map-ref (room-ctx) "children") "did:ma:runtime#lamp")"#,
        &env
    ));
    assert!(eval_bool(
        r#"(not (map-has-key? (map-ref (room-ctx) "children") "did:ma:runtime#hidden-coin"))"#,
        &env
    ));
}

#[test]
fn room_hidden_thing_arrival_is_not_broadcast() {
    let env = room_env();
    ma_scheme_actor::state::set_config(make_config("did:ma:runtime", "did:ma:runtime#room"));
    eval_all(
        r#"
        (test-did-presence! "did:ma:alice"
          (make-map "parent" "did:ma:runtime#room"
                    "name" "Alice"
                    "nick" "Alice"
                    "description" "A visitor."
                    "rev" 1))
        "#,
        &env,
    )
    .unwrap();

    let content = eval_all(
        r#"(make-map "actor" "did:ma:runtime#hidden-coin"
                      "kind" "thing"
                      "protocol" "/ma/thing/0.0.1"
                      "parent" "did:ma:runtime#room"
                      "name" "hidden-coin"
                      "nick" "hidden-coin"
                      "description" "A hidden coin."
                      "visible" "false")"#,
        &env,
    )
    .unwrap();
    env.define(Rc::from("content"), content);
    env.define(
        Rc::from("msg"),
        sample_msg(
            "did:ma:runtime#hidden-coin",
            "did:ma:runtime#room",
            Value::symbol(":parent"),
        ),
    );
    eval_all("((find-method :parent) (list content) msg)", &env).unwrap();

    // Admitted, but no :arrive reaches Alice — only the room sweep (:child)
    // and the hidden child's own :here.
    assert!(has_child(&env, "did:ma:runtime#hidden-coin"));
    assert_eq!(eval_int("(get-prop \"sent-count\")", &env), 3);
    assert!(eval_bool(
        "(equal? (car (get-prop \"sent-term:1\")) :child)",
        &env
    ));
    assert!(eval_bool(
        "(equal? (car (get-prop \"sent-term:2\")) :child)",
        &env
    ));
    assert!(eval_bool(
        "(equal? (car (get-prop \"sent-term:3\")) :here)",
        &env
    ));
}

#[test]
fn room_hidden_child_leave_is_not_broadcast() {
    let env = room_env();
    ma_scheme_actor::state::set_config(make_config("did:ma:runtime", "did:ma:runtime#room"));
    eval_all(
        r#"
        (test-did-presence! "did:ma:alice"
          (make-map "parent" "did:ma:runtime#room"
                    "name" "Alice"
                    "nick" "Alice"
                    "description" "A visitor."
                    "rev" 1))
        (remember-child! (make-map "actor" "did:ma:runtime#hidden-coin"
                                   "kind" "thing"
                                   "protocol" "/ma/thing/0.0.1"
                                   "parent" "did:ma:runtime#room"
                                   "name" "hidden-coin"
                                   "nick" "hidden-coin"
                                   "description" "A hidden coin."
                                   "visible" "false"))
        "#,
        &env,
    )
    .unwrap();

    env.define(
        Rc::from("msg"),
        sample_msg(
            "did:ma:runtime#hidden-coin",
            "did:ma:runtime#room",
            Value::symbol(":leave"),
        ),
    );
    eval_all("((find-method :leave) (list) msg)", &env).unwrap();

    // The child is gone, but no :leave reaches Alice.
    assert!(!has_child(&env, "did:ma:runtime#hidden-coin"));
    assert!(eval_bool("(not (has-prop? \"sent-count\"))", &env));
}

#[test]
fn room_hidden_child_ctx_change_is_not_broadcast() {
    let env = room_env();
    ma_scheme_actor::state::set_config(make_config("did:ma:runtime", "did:ma:runtime#room"));
    eval_all(
        r#"
        (test-did-presence! "did:ma:alice"
          (make-map "parent" "did:ma:runtime#room"
                    "name" "Alice"
                    "nick" "Alice"
                    "description" "A visitor."
                    "rev" 1))
        (remember-child! (make-map "actor" "did:ma:runtime#hidden-coin"
                                   "kind" "thing"
                                   "protocol" "/ma/thing/0.0.1"
                                   "parent" "did:ma:runtime#room"
                                   "name" "hidden-coin"
                                   "nick" "hidden-coin"
                                   "description" "A hidden coin."
                                   "visible" "false"))
        "#,
        &env,
    )
    .unwrap();

    // The hidden child re-announces with a changed nick.
    let content = eval_all(
        r#"(make-map "actor" "did:ma:runtime#hidden-coin"
                      "kind" "thing"
                      "protocol" "/ma/thing/0.0.1"
                      "parent" "did:ma:runtime#room"
                      "name" "hidden-coin"
                      "nick" "renamed-coin"
                      "description" "A hidden coin."
                      "visible" "false")"#,
        &env,
    )
    .unwrap();
    env.define(Rc::from("content"), content);
    env.define(
        Rc::from("msg"),
        sample_msg(
            "did:ma:runtime#hidden-coin",
            "did:ma:runtime#room",
            Value::symbol(":parent"),
        ),
    );
    eval_all("((find-method :parent) (list content) msg)", &env).unwrap();

    // The stored ctx is replaced, but no :child-ctx reaches Alice — only the
    // ordinary room sweep's :child acks.
    assert_eq!(
        eval_str(
            "(ctx-text (child-ctx \"did:ma:runtime#hidden-coin\") \"nick\")",
            &env
        ),
        "renamed-coin"
    );
    assert_eq!(eval_int("(get-prop \"sent-count\")", &env), 2);
    assert!(eval_bool(
        "(equal? (car (get-prop \"sent-term:1\")) :child)",
        &env
    ));
    assert!(eval_bool(
        "(equal? (car (get-prop \"sent-term:2\")) :child)",
        &env
    ));
}

#[test]
fn room_hidden_child_say_is_not_broadcast() {
    let env = room_env();
    ma_scheme_actor::state::set_config(make_config("did:ma:runtime", "did:ma:runtime#room"));
    eval_all(
        r#"
        (test-did-presence! "did:ma:alice"
          (make-map "parent" "did:ma:runtime#room"
                    "name" "Alice"
                    "nick" "Alice"
                    "description" "A visitor."
                    "rev" 1))
        (remember-child! (make-map "actor" "did:ma:runtime#hidden-coin"
                                   "kind" "thing"
                                   "protocol" "/ma/thing/0.0.1"
                                   "parent" "did:ma:runtime#room"
                                   "name" "hidden-coin"
                                   "nick" "hidden-coin"
                                   "description" "A hidden coin."
                                   "visible" "false"))
        "#,
        &env,
    )
    .unwrap();

    env.define(
        Rc::from("msg"),
        sample_msg(
            "did:ma:runtime#hidden-coin",
            "did:ma:runtime#room",
            Value::list(vec![Value::symbol(":say"), Value::str("hello")]),
        ),
    );
    eval_all("((find-method :say) (list \"hello\") msg)", &env).unwrap();

    // No :say event carries the hidden speaker's ctx to anyone; the speaker
    // is still acknowledged.
    assert!(eval_bool("(not (has-prop? \"sent-count\"))", &env));
    assert_eq!(
        eval_all("(get-prop \"reply-term:1\")", &env).unwrap(),
        Value::symbol(":ok")
    );
}

// ── Trigger actor ──────────────────────────────────────────────────────────

fn trigger_env() -> Rc<ma_scheme_actor::env::Env> {
    ma_scheme_actor::state::load_from_cbor(&empty_state_cbor()).unwrap();
    let env = new_root_env();
    ma_scheme_actor::state::install(&env);
    ma_scheme_actor::msg::install(&env);
    eval_all(include_str!("../stdlib.ma"), &env).unwrap();
    eval_all(include_str!("../actor.ma"), &env).unwrap();
    eval_all(include_str!("../state.ma"), &env).unwrap();
    eval_all(include_str!("../node.ma"), &env).unwrap();
    eval_all(include_str!("../../actors/trigger.ma"), &env).unwrap();
    eval_all(
        r#"
        (define (ma-send! target term)
          (inc-prop! "sent-count" 1)
          (set-prop! (string-append "sent-target:" (number->string (get-prop "sent-count"))) target)
          (set-prop! (string-append "sent-term:" (number->string (get-prop "sent-count"))) term))
        (define (ma-reply! msg term)
          (inc-prop! "reply-count" 1)
          (set-prop! (string-append "reply-term:" (number->string (get-prop "reply-count"))) term))
        (define (ma-save-state!) #f)
        (define (ma-random n) 42)
        (define (test-trigger-env!)
          (set-prop! "parent" "did:ma:runtime#room")
          (set-prop! "owner" "did:ma:alice")
          (set-prop! "parent-ctx"
            (make-map "children"
              (make-map
                "did:ma:alice" (make-map "actor" "did:ma:alice" "nick" "Alice" "name" "Alice" "kind" "agent" "protocol" "/ma/agent/0.0.1")
                "did:ma:bob" (make-map "actor" "did:ma:bob" "nick" "Bob" "name" "Bob" "kind" "agent" "protocol" "/ma/agent/0.0.1")))))
        ; The trigger is already placed and acknowledged by its parent, so the
        ; handshake repair hook stays quiet during the rule updates under test.
        (set! parent-confirmed? #t)
        "#,
        &env,
    )
    .unwrap();
    eval_all("(test-trigger-env!)", &env).unwrap();
    env
}

fn count_msg(
    env: &Rc<ma_scheme_actor::env::Env>,
    from: &str,
    did: &str,
    name: &str,
    delta: i64,
) -> Value {
    let _ = env;
    sample_msg(
        from,
        "did:ma:runtime#room",
        Value::list(vec![
            Value::symbol(":count"),
            Value::str(did),
            Value::str(name),
            Value::Int(delta),
        ]),
    )
}

#[test]
fn trigger_count_self_and_owner_manage_counters() {
    let env = trigger_env();

    // Bob counts his own jokes (self-authorised).
    env.define(
        Rc::from("msg"),
        count_msg(&env, "did:ma:bob", "did:ma:bob", "num_jokes", 1),
    );
    eval_all("(on-message msg)", &env).unwrap();
    assert_eq!(
        eval_int("(counter-value \"did:ma:bob\" \"num_jokes\")", &env),
        1
    );

    // The owner sets an absolute value (override).
    env.define(
        Rc::from("set_msg"),
        sample_msg(
            "did:ma:alice",
            "did:ma:runtime#room",
            Value::list(vec![
                Value::symbol(":set"),
                Value::str("did:ma:bob"),
                Value::str("karma_points"),
                Value::Int(200),
            ]),
        ),
    );
    eval_all("(on-message set_msg)", &env).unwrap();
    assert_eq!(
        eval_int("(counter-value \"did:ma:bob\" \"karma_points\")", &env),
        200
    );

    // A negative delta on the owner's behalf adjusts down.
    env.define(
        Rc::from("adjust_msg"),
        count_msg(&env, "did:ma:alice", "did:ma:bob", "karma_points", -500),
    );
    eval_all("(on-message adjust_msg)", &env).unwrap();
    assert_eq!(
        eval_int("(counter-value \"did:ma:bob\" \"karma_points\")", &env),
        -300
    );

    // Self-reset.
    env.define(
        Rc::from("reset_msg"),
        sample_msg(
            "did:ma:bob",
            "did:ma:runtime#room",
            Value::list(vec![
                Value::symbol(":reset"),
                Value::str("did:ma:bob"),
                Value::str("num_jokes"),
            ]),
        ),
    );
    eval_all("(on-message reset_msg)", &env).unwrap();
    assert_eq!(
        eval_int("(counter-value \"did:ma:bob\" \"num_jokes\")", &env),
        0
    );

    // The full counter map is queryable by any room child.
    env.define(
        Rc::from("query_msg"),
        sample_msg(
            "did:ma:bob",
            "did:ma:runtime#room",
            Value::list(vec![Value::symbol(":counters?")]),
        ),
    );
    eval_all("(on-message query_msg)", &env).unwrap();
    let reply = eval_all("(car (cdr (get-prop \"reply-term:5\")))", &env).unwrap();
    let expected = eval_all(
        r#"(make-map "did:ma:bob" (make-map "karma_points" -300))"#,
        &env,
    )
    .unwrap();
    assert_eq!(reply, expected);
}

#[test]
fn trigger_room_counter_accepts_any_present_child() {
    let env = trigger_env();

    // Bob (present in the room) increments the room's own shared counter.
    env.define(
        Rc::from("msg"),
        count_msg(&env, "did:ma:bob", "did:ma:runtime#room", "visits", 1),
    );
    eval_all("(on-message msg)", &env).unwrap();
    assert_eq!(
        eval_int("(counter-value \"did:ma:runtime#room\" \"visits\")", &env),
        1
    );
}

#[test]
fn trigger_rejects_unauthorised_count() {
    let env = trigger_env();

    // A stranger who is not a child, not the owner, and not the did itself.
    env.define(
        Rc::from("msg"),
        count_msg(&env, "did:ma:mallory", "did:ma:bob", "num_jokes", 1),
    );
    eval_all("(on-message msg)", &env).unwrap();
    assert_eq!(
        eval_int("(counter-value \"did:ma:bob\" \"num_jokes\")", &env),
        0
    );
    assert_eq!(
        eval_all("(car (get-prop \"reply-term:1\"))", &env).unwrap(),
        Value::symbol(":error")
    );
}

#[test]
fn trigger_rule_narrates_on_count_threshold() {
    let env = trigger_env();

    // The owner installs a rule: on "num_jokes" count 2 → narrate.
    let content = eval_all(
        r#"(list :trigger "joke-2" "num_jokes" "count" 2 :narrate "To vitser! Haha.")"#,
        &env,
    )
    .unwrap();
    env.define(
        Rc::from("rule_msg"),
        sample_msg("did:ma:alice", "did:ma:runtime#room", content),
    );
    eval_all("(on-message rule_msg)", &env).unwrap();
    assert_eq!(
        eval_all("(get-prop \"reply-term:1\")", &env).unwrap(),
        Value::symbol(":ok")
    );

    // One joke: no fire yet.
    env.define(
        Rc::from("c1"),
        count_msg(&env, "did:ma:bob", "did:ma:bob", "num_jokes", 1),
    );
    eval_all("(on-message c1)", &env).unwrap();
    assert_eq!(
        eval_all("(get-prop \"sent-count\")", &env).unwrap(),
        Value::Bool(false)
    );

    // Two jokes: the rule fires a room-wide narration.
    env.define(
        Rc::from("c2"),
        count_msg(&env, "did:ma:bob", "did:ma:bob", "num_jokes", 1),
    );
    eval_all("(on-message c2)", &env).unwrap();
    assert_eq!(
        eval_str("(get-prop \"sent-target:1\")", &env),
        "did:ma:runtime#room"
    );
    assert_eq!(
        eval_all("(get-prop \"sent-term:1\")", &env).unwrap(),
        Value::list(vec![
            Value::symbol(":narrate"),
            Value::str("To vitser! Haha.")
        ])
    );
}

#[test]
fn trigger_rule_narrates_to_scope_did_with_template() {
    let env = trigger_env();

    // Per-identity rule: every 2nd arrival salutes the arriver personally,
    // with the counter value and name substituted into the text.
    let content = eval_all(
        r#"(list :trigger "salute" :arrive "every" 2 :narrate_to
             "Velkommen tilbake, " (list :did-name) "! Du har vært her "
             (list :did-counter :arrive) " ganger.")"#,
        &env,
    )
    .unwrap();
    env.define(
        Rc::from("rule_msg"),
        sample_msg("did:ma:alice", "did:ma:runtime#room", content),
    );
    eval_all("(on-message rule_msg)", &env).unwrap();

    let alice_ctx = eval_all(
        r#"(make-map "actor" "did:ma:alice" "nick" "Alice" "kind" "agent" "protocol" "/ma/agent/0.0.1")"#,
        &env,
    )
    .unwrap();
    let arrive = || {
        sample_msg(
            "did:ma:runtime#room",
            "did:ma:runtime#room",
            Value::list(vec![
                Value::symbol(":event"),
                Value::symbol(":arrive"),
                alice_ctx.clone(),
            ]),
        )
    };

    env.define(Rc::from("a1"), arrive());
    eval_all("(on-message a1)", &env).unwrap();
    assert_eq!(
        eval_all("(get-prop \"sent-count\")", &env).unwrap(),
        Value::Bool(false)
    );

    env.define(Rc::from("a2"), arrive());
    eval_all("(on-message a2)", &env).unwrap();
    assert_eq!(
        eval_str("(get-prop \"sent-target:1\")", &env),
        "did:ma:runtime#room"
    );
    assert_eq!(
        eval_all("(get-prop \"sent-term:1\")", &env).unwrap(),
        Value::list(vec![
            Value::symbol(":narrate-to"),
            Value::str("did:ma:alice"),
            Value::str("Velkommen tilbake, Alice! Du har vært her 2 ganger.")
        ])
    );
}

#[test]
fn trigger_rule_scoped_to_explicit_did() {
    let env = trigger_env();

    // A rule scoped to one identity fires only when that DID's counter
    // crosses the threshold; other DIDs' arrivals never touch its state.
    let content = eval_all(
        r#"(list :trigger "bob-2nd" :arrive "did" "did:ma:bob" "count" 2 :narrate_to
             "Bob! Dette er ditt " (list :did-counter :arrive) ". besøk.")"#,
        &env,
    )
    .unwrap();
    env.define(
        Rc::from("rule_msg"),
        sample_msg("did:ma:alice", "did:ma:runtime#room", content),
    );
    eval_all("(on-message rule_msg)", &env).unwrap();
    assert_eq!(
        eval_all("(get-prop \"reply-term:1\")", &env).unwrap(),
        Value::symbol(":ok")
    );

    let arrive = |did: &str, nick: &str| {
        let ctx = eval_all(
            &format!(
                r#"(make-map "actor" "{}" "nick" "{}" "kind" "agent" "protocol" "/ma/agent/0.0.1")"#,
                did, nick
            ),
            &env,
        )
        .unwrap();
        sample_msg(
            "did:ma:runtime#room",
            "did:ma:runtime#room",
            Value::list(vec![Value::symbol(":event"), Value::symbol(":arrive"), ctx]),
        )
    };

    // Alice arrives twice: the rule is scoped to Bob, so nothing fires.
    env.define(Rc::from("a1"), arrive("did:ma:alice", "Alice"));
    eval_all("(on-message a1)", &env).unwrap();
    env.define(Rc::from("a2"), arrive("did:ma:alice", "Alice"));
    eval_all("(on-message a2)", &env).unwrap();
    assert_eq!(
        eval_all("(get-prop \"sent-count\")", &env).unwrap(),
        Value::Bool(false)
    );

    // Bob arrives once: no fire yet.
    env.define(Rc::from("b1"), arrive("did:ma:bob", "Bob"));
    eval_all("(on-message b1)", &env).unwrap();
    assert_eq!(
        eval_all("(get-prop \"sent-count\")", &env).unwrap(),
        Value::Bool(false)
    );

    // Bob's second arrival crosses the threshold: the rule fires, targeted
    // at Bob, with his own counter value rendered into the text.
    env.define(Rc::from("b2"), arrive("did:ma:bob", "Bob"));
    eval_all("(on-message b2)", &env).unwrap();
    assert_eq!(
        eval_str("(get-prop \"sent-target:1\")", &env),
        "did:ma:runtime#room"
    );
    assert_eq!(
        eval_all("(get-prop \"sent-term:1\")", &env).unwrap(),
        Value::list(vec![
            Value::symbol(":narrate-to"),
            Value::str("did:ma:bob"),
            Value::str("Bob! Dette er ditt 2. besøk.")
        ])
    );
}

#[test]
fn trigger_public_counter_functions() {
    let env = trigger_env();

    // Direct, codeable counter manipulation — no wire verb, no authorisation
    // gate; bespoke behaviour code is trusted.
    eval_all(r#"(trigger-count "num_jokes" "did:ma:bob" 2 #f)"#, &env).unwrap();
    assert_eq!(
        eval_int("(counter-value \"did:ma:bob\" \"num_jokes\")", &env),
        2
    );
    eval_all(r#"(trigger-set "karma_points" "did:ma:bob" 200 #f)"#, &env).unwrap();
    assert_eq!(
        eval_int("(counter-value \"did:ma:bob\" \"karma_points\")", &env),
        200
    );
    eval_all(r#"(trigger-reset! "num_jokes" "did:ma:bob")"#, &env).unwrap();
    assert_eq!(
        eval_int("(counter-value \"did:ma:bob\" \"num_jokes\")", &env),
        0
    );

    // A rule watching the counter fires when a direct count crosses it.
    let content = eval_all(
        r#"(list :trigger "joke-1" "num_jokes" "count" 1 :narrate "En vits!")"#,
        &env,
    )
    .unwrap();
    env.define(
        Rc::from("rule_msg"),
        sample_msg("did:ma:alice", "did:ma:runtime#room", content),
    );
    eval_all("(on-message rule_msg)", &env).unwrap();

    env.define(
        Rc::from("m"),
        sample_msg(
            "did:ma:bob",
            "did:ma:runtime#room",
            Value::symbol(":anything"),
        ),
    );
    eval_all(r#"(trigger-count "num_jokes" "did:ma:bob" 1 m)"#, &env).unwrap();
    assert_eq!(
        eval_all("(get-prop \"sent-term:1\")", &env).unwrap(),
        Value::list(vec![Value::symbol(":narrate"), Value::str("En vits!")])
    );
}

#[test]
fn trigger_automatically_counts_room_events() {
    let env = trigger_env();
    let bob_ctx = eval_all(
        r#"(make-map "actor" "did:ma:bob" "nick" "Bob" "kind" "agent" "protocol" "/ma/agent/0.0.1")"#,
        &env,
    )
    .unwrap();

    // Arrival, speech, and departure each count under the subject DID, all
    // arriving through the single :event envelope the room broadcasts use.
    env.define(
        Rc::from("arrive_msg"),
        sample_msg(
            "did:ma:runtime#room",
            "did:ma:runtime#room",
            Value::list(vec![
                Value::symbol(":event"),
                Value::symbol(":arrive"),
                bob_ctx.clone(),
            ]),
        ),
    );
    eval_all("(on-message arrive_msg)", &env).unwrap();
    assert_eq!(
        eval_int("(counter-value \"did:ma:bob\" \":arrive\")", &env),
        1
    );

    env.define(
        Rc::from("say_msg"),
        sample_msg(
            "did:ma:runtime#room",
            "did:ma:runtime#room",
            Value::list(vec![
                Value::symbol(":event"),
                Value::symbol(":say"),
                bob_ctx.clone(),
                Value::str("hello"),
            ]),
        ),
    );
    eval_all("(on-message say_msg)", &env).unwrap();
    assert_eq!(eval_int("(counter-value \"did:ma:bob\" \":say\")", &env), 1);

    env.define(
        Rc::from("leave_msg"),
        sample_msg(
            "did:ma:runtime#room",
            "did:ma:runtime#room",
            Value::list(vec![
                Value::symbol(":event"),
                Value::symbol(":leave"),
                bob_ctx.clone(),
            ]),
        ),
    );
    eval_all("(on-message leave_msg)", &env).unwrap();
    assert_eq!(
        eval_int("(counter-value \"did:ma:bob\" \":leave\")", &env),
        1
    );

    // Departure counts but never prunes: the arrival and speech totals
    // survive, so cross-session visit rules keep their history.
    assert_eq!(
        eval_int("(counter-value \"did:ma:bob\" \":arrive\")", &env),
        1
    );
    assert_eq!(eval_int("(counter-value \"did:ma:bob\" \":say\")", &env), 1);
}

#[test]
fn trigger_rejects_invalid_rule() {
    let env = trigger_env();

    // A rule with an unknown template function must be rejected at setup.
    let content = eval_all(
        r#"(list :trigger "bad" "x" "count" 3 :narrate (list :bogus))"#,
        &env,
    )
    .unwrap();
    env.define(
        Rc::from("rule_msg"),
        sample_msg("did:ma:alice", "did:ma:runtime#room", content),
    );
    eval_all("(on-message rule_msg)", &env).unwrap();
    assert_eq!(
        eval_all("(car (get-prop \"reply-term:1\"))", &env).unwrap(),
        Value::symbol(":error")
    );
    assert_eq!(eval_int("(list-length (trigger-rules))", &env), 0);
}

#[test]
fn trigger_rule_once_fires_only_first_time() {
    let env = trigger_env();

    // A once-rule fires on the first qualifying update and then never again,
    // even when the counter keeps climbing.
    let content = eval_all(
        r#"(list :trigger "welcome" :arrive "once" :narrate_to
             "Velkommen, " (list :did-name) "!")"#,
        &env,
    )
    .unwrap();
    env.define(
        Rc::from("rule_msg"),
        sample_msg("did:ma:alice", "did:ma:runtime#room", content),
    );
    eval_all("(on-message rule_msg)", &env).unwrap();

    let arrive = |did: &str, nick: &str| {
        let ctx = eval_all(
            &format!(
                r#"(make-map "actor" "{}" "nick" "{}" "kind" "agent" "protocol" "/ma/agent/0.0.1")"#,
                did, nick
            ),
            &env,
        )
        .unwrap();
        sample_msg(
            "did:ma:runtime#room",
            "did:ma:runtime#room",
            Value::list(vec![Value::symbol(":event"), Value::symbol(":arrive"), ctx]),
        )
    };

    // First arrival fires once.
    env.define(Rc::from("a1"), arrive("did:ma:bob", "Bob"));
    eval_all("(on-message a1)", &env).unwrap();
    assert_eq!(
        eval_all("(get-prop \"sent-term:1\")", &env).unwrap(),
        Value::list(vec![
            Value::symbol(":narrate-to"),
            Value::str("did:ma:bob"),
            Value::str("Velkommen, Bob!")
        ])
    );

    // Second arrival: the rule has already fired, so it stays silent.
    env.define(Rc::from("a2"), arrive("did:ma:bob", "Bob"));
    eval_all("(on-message a2)", &env).unwrap();
    assert_eq!(
        eval_all("(get-prop \"sent-count\")", &env).unwrap(),
        Value::Int(1)
    );
}

#[test]
fn trigger_rule_within_fires_on_simultaneous_updates() {
    let env = trigger_env();

    // Two different DIDs updating the same counter within 5 seconds is the
    // "talking at once" case: the second update fires.
    let content = eval_all(
        r#"(list :trigger "overlap" :arrive "within" 5 :narrate "To på en gang!")"#,
        &env,
    )
    .unwrap();
    env.define(
        Rc::from("rule_msg"),
        sample_msg("did:ma:alice", "did:ma:runtime#room", content),
    );
    eval_all("(on-message rule_msg)", &env).unwrap();

    let arrive_at = |did: &str, nick: &str, at: i64| {
        let ctx = eval_all(
            &format!(
                r#"(make-map "actor" "{}" "nick" "{}" "kind" "agent" "protocol" "/ma/agent/0.0.1")"#,
                did, nick
            ),
            &env,
        )
        .unwrap();
        sample_msg_at(
            "did:ma:runtime#room",
            "did:ma:runtime#room",
            Value::list(vec![Value::symbol(":event"), Value::symbol(":arrive"), ctx]),
            at,
        )
    };

    // Alice arrives at t=1 — no overlap yet.
    env.define(Rc::from("a1"), arrive_at("did:ma:alice", "Alice", 1));
    eval_all("(on-message a1)", &env).unwrap();
    assert_eq!(
        eval_all("(get-prop \"sent-count\")", &env).unwrap(),
        Value::Bool(false)
    );

    // Bob arrives at t=3 — within 5s of Alice's update: fires.
    env.define(Rc::from("b1"), arrive_at("did:ma:bob", "Bob", 3));
    eval_all("(on-message b1)", &env).unwrap();
    assert_eq!(
        eval_all("(get-prop \"sent-term:1\")", &env).unwrap(),
        Value::list(vec![
            Value::symbol(":narrate"),
            Value::str("To på en gang!")
        ])
    );

    // Carol arrives at t=30 — long after the last update: no fire.
    env.define(Rc::from("c1"), arrive_at("did:ma:carol", "Carol", 30));
    eval_all("(on-message c1)", &env).unwrap();
    assert_eq!(
        eval_all("(get-prop \"sent-count\")", &env).unwrap(),
        Value::Int(1)
    );
}

#[test]
fn trigger_rule_removal_and_listing() {
    let env = trigger_env();

    // Install two rules; the owner can list them all.
    let install = |id: &str| {
        let content = eval_all(
            &format!(
                r#"(list :trigger "{}" :arrive "once" :narrate "regel {}")"#,
                id, id
            ),
            &env,
        )
        .unwrap();
        sample_msg("did:ma:alice", "did:ma:runtime#room", content)
    };

    env.define(Rc::from("r1"), install("one"));
    eval_all("(on-message r1)", &env).unwrap();
    env.define(Rc::from("r2"), install("two"));
    eval_all("(on-message r2)", &env).unwrap();
    assert_eq!(eval_int("(list-length (trigger-rules))", &env), 2);

    env.define(
        Rc::from("list_msg"),
        sample_msg(
            "did:ma:alice",
            "did:ma:runtime#room",
            Value::list(vec![Value::symbol(":triggers?")]),
        ),
    );
    eval_all("(on-message list_msg)", &env).unwrap();
    let reply = eval_all("(car (cdr (get-prop \"reply-term:3\")))", &env).unwrap();
    env.define(Rc::from("rules"), reply);
    assert_eq!(
        eval_all("(list-length rules)", &env).unwrap(),
        Value::Int(2)
    );

    // A non-owner may not list triggers.
    env.define(
        Rc::from("evil_msg"),
        sample_msg(
            "did:ma:bob",
            "did:ma:runtime#room",
            Value::list(vec![Value::symbol(":triggers?")]),
        ),
    );
    eval_all("(on-message evil_msg)", &env).unwrap();
    assert_eq!(
        eval_all("(car (get-prop \"reply-term:4\"))", &env).unwrap(),
        Value::symbol(":error")
    );

    // Remove one rule by id: the rule and its state are gone.
    env.define(
        Rc::from("rm_msg"),
        sample_msg(
            "did:ma:alice",
            "did:ma:runtime#room",
            Value::list(vec![Value::symbol(":trigger"), Value::str("one")]),
        ),
    );
    eval_all("(on-message rm_msg)", &env).unwrap();
    assert_eq!(eval_int("(list-length (trigger-rules))", &env), 1);
    assert_eq!(
        eval_all("(map-has-key? (trigger-state) \"one\")", &env).unwrap(),
        Value::Bool(false)
    );
}

#[test]
fn trigger_random_rule_fires_on_every_update_with_max_one() {
    let env = trigger_env();

    // random 1 is the deterministic floor: the re-rolled gap is always 1, so
    // the rule fires on every qualifying update, exactly like every 1.
    let content = eval_all(
        r#"(list :trigger "cat-every" :say "random" 1 :narrate "A cat walks past the doorway.")"#,
        &env,
    )
    .unwrap();
    env.define(
        Rc::from("rule_msg"),
        sample_msg("did:ma:alice", "did:ma:runtime#room", content),
    );
    eval_all("(on-message rule_msg)", &env).unwrap();
    assert_eq!(
        eval_all("(get-prop \"reply-term:1\")", &env).unwrap(),
        Value::symbol(":ok")
    );
    let rule = "(car (get-prop \"triggers\"))";
    assert_eq!(eval_str(&format!("(map-ref {rule} \"on\")"), &env), ":say");
    assert_eq!(eval_int(&format!("(map-ref {rule} \"random\")"), &env), 1);
    // Installing a counter rule sends nothing — no #scheduler registration.
    assert_eq!(
        eval_all("(get-prop \"sent-count\")", &env).unwrap(),
        Value::Bool(false)
    );

    // Three say-events by Bob → three narrations to the room.
    for _ in 0..3 {
        env.define(
            Rc::from("c"),
            count_msg(&env, "did:ma:bob", "did:ma:bob", ":say", 1),
        );
        eval_all("(on-message c)", &env).unwrap();
    }
    assert_eq!(eval_int("(get-prop \"sent-count\")", &env), 3);
    assert_eq!(
        eval_all("(get-prop \"sent-term:1\")", &env).unwrap(),
        Value::list(vec![
            Value::symbol(":narrate"),
            Value::str("A cat walks past the doorway."),
        ])
    );
    assert_eq!(
        eval_str("(get-prop \"sent-target:1\")", &env),
        "did:ma:runtime#room"
    );
}

#[test]
fn trigger_random_rule_fires_at_random_points_in_the_update_stream() {
    let env = trigger_env();

    // random 3 re-rolls a 1..3 gap after every fire, so over 30 updates there
    // are guaranteed to be at least 10 fires (worst case: every gap is 3) and
    // at most 30 (never more than one fire per update). The rule therefore
    // fires at random points in the stream rather than on every update.
    let content = eval_all(
        r#"(list :trigger "cat-random" :say "random" 3 :narrate "A cat walks past the doorway.")"#,
        &env,
    )
    .unwrap();
    env.define(
        Rc::from("rule_msg"),
        sample_msg("did:ma:alice", "did:ma:runtime#room", content),
    );
    eval_all("(on-message rule_msg)", &env).unwrap();
    assert_eq!(
        eval_all("(get-prop \"reply-term:1\")", &env).unwrap(),
        Value::symbol(":ok")
    );

    // A different counter never fires this rule.
    for _ in 0..5 {
        env.define(
            Rc::from("a"),
            count_msg(&env, "did:ma:bob", "did:ma:bob", ":arrive", 1),
        );
        eval_all("(on-message a)", &env).unwrap();
    }
    assert_eq!(
        eval_all("(get-prop \"sent-count\") ", &env).unwrap(),
        Value::Bool(false)
    );

    for _ in 0..30 {
        env.define(
            Rc::from("c"),
            count_msg(&env, "did:ma:bob", "did:ma:bob", ":say", 1),
        );
        eval_all("(on-message c)", &env).unwrap();
    }
    let fires = eval_int("(get-prop \"sent-count\")", &env);
    assert!(
        (10..=30).contains(&fires),
        "expected 10..=30 fires over 30 updates, got {fires}"
    );
    assert_eq!(
        eval_str("(get-prop \"sent-target:1\")", &env),
        "did:ma:runtime#room"
    );
}

#[test]
fn trigger_rejects_malformed_random_rules() {
    let env = trigger_env();

    // A random condition needs a numeric, positive N and a proper method
    // verb; the counterless random grammar (random where the counter goes) is
    // likewise invalid — it leaves a number in the method position.
    let cases = vec![
        // Non-numeric N falls through to every 1 with `random` as the method.
        "(list :trigger \"bad\" :say \"random\" \"x\" :narrate \"text\")",
        // Zero and negative N are rejected by valid-rule?.
        "(list :trigger \"bad\" :say \"random\" 0 :narrate \"text\")",
        "(list :trigger \"bad\" :say \"random\" -5 :narrate \"text\")",
        // The old scheduler-era counterless form: no method after N.
        "(list :trigger \"bad\" \"random\" 60 :narrate \"text\")",
    ];
    for (i, case) in cases.iter().enumerate() {
        let content = eval_all(case, &env).unwrap();
        env.define(
            Rc::from("bad_msg"),
            sample_msg("did:ma:alice", "did:ma:runtime#room", content),
        );
        eval_all("(on-message bad_msg)", &env).unwrap();
        assert_eq!(
            eval_all(&format!("(car (get-prop \"reply-term:{}\"))", i + 1), &env).unwrap(),
            Value::symbol(":error")
        );
        assert_eq!(eval_int("(list-length (trigger-rules))", &env), 0);
    }
}

// ── Trigger relocation ─────────────────────────────────────────────────────

#[test]
fn trigger_accepts_set_parent_from_current_parent() {
    let env = trigger_env();
    ma_scheme_actor::state::set_config(make_config("did:ma:runtime", "did:ma:runtime#room"));

    // The room (current parent) relocates the trigger with the ordinary
    // :set-parent flow — the wire verb avatar.zscheme's `drop` sends after
    // forge birthed the trigger into the forger's hand. Without this
    // registration the actor silently ignored the verb and the client's RPC
    // timed out with a cancelled reply channel.
    env.define(
        Rc::from("msg"),
        sample_msg(
            "did:ma:runtime#room",
            "did:ma:runtime#room",
            Value::list(vec![
                Value::symbol(":set-parent"),
                Value::str("did:ma:runtime#room2"),
            ]),
        ),
    );
    eval_all("(on-message msg)", &env).unwrap();
    assert_eq!(
        eval_all("(get-prop \"pending-parent\")", &env).unwrap(),
        Value::Str("did:ma:runtime#room2".to_string().into())
    );
    // The ordinary `:ok` ack, not silence.
    assert_eq!(
        eval_all("(get-prop \"reply-term:1\")", &env).unwrap(),
        eval_all(r#"(list :ok "set-parent requested")"#, &env).unwrap()
    );
}

#[test]
fn trigger_accepts_hold_from_room_child() {
    let env = trigger_env();
    ma_scheme_actor::state::set_config(make_config("did:ma:runtime", "did:ma:runtime#room"));

    // Alice (present in the room) picks the trigger up with the ownership-
    // blind :hold flow, exactly like any other movable node.
    env.define(
        Rc::from("msg"),
        sample_msg(
            "did:ma:alice",
            "did:ma:runtime#room",
            Value::list(vec![Value::symbol(":hold")]),
        ),
    );
    eval_all("(on-message msg)", &env).unwrap();
    assert_eq!(
        eval_all("(get-prop \"pending-parent\")", &env).unwrap(),
        Value::Str("did:ma:alice".to_string().into())
    );
    assert_eq!(
        eval_all("(get-prop \"reply-term:1\")", &env).unwrap(),
        eval_all(r#"(list :ok "hold requested")"#, &env).unwrap()
    );
}

#[test]
fn trigger_accepts_put_from_current_parent() {
    let env = trigger_env();
    ma_scheme_actor::state::set_config(make_config("did:ma:runtime", "did:ma:runtime#room"));

    // `keep` / `put <item> in <container>` send :put to the item. The current
    // parent may initiate; the reply carries a transfer id and root receives
    // the :put-request relay.
    env.define(
        Rc::from("msg"),
        sample_msg(
            "did:ma:runtime#room",
            "did:ma:runtime#room",
            Value::list(vec![
                Value::symbol(":put"),
                Value::str("did:ma:runtime#vadsek"),
            ]),
        ),
    );
    eval_all("(on-message msg)", &env).unwrap();
    let reply = eval_all("(get-prop \"reply-term:1\")", &env).unwrap();
    env.define(Rc::from("reply"), reply);
    assert_eq!(eval_all("(car reply)", &env).unwrap(), Value::symbol(":ok"));
    // The relay went to root as :put-request with the container target.
    assert_eq!(
        eval_all("(get-prop \"sent-target:1\")", &env).unwrap(),
        Value::Str("did:ma:runtime#root".to_string().into())
    );
    assert_eq!(
        eval_all("(car (get-prop \"sent-term:1\"))", &env).unwrap(),
        Value::symbol(":put-request")
    );
}

#[test]
fn trigger_fixed_blocks_relocation_verbs() {
    let env = trigger_env();
    ma_scheme_actor::state::set_config(make_config("did:ma:runtime", "did:ma:runtime#room"));
    eval_all(r#"(set-prop! "fixed" "true")"#, &env).unwrap();

    // :set-parent from the current parent is refused.
    env.define(
        Rc::from("sp_msg"),
        sample_msg(
            "did:ma:runtime#room",
            "did:ma:runtime#room",
            Value::list(vec![
                Value::symbol(":set-parent"),
                Value::str("did:ma:runtime#room2"),
            ]),
        ),
    );
    eval_all("(on-message sp_msg)", &env).unwrap();
    assert_eq!(
        eval_all("(car (get-prop \"reply-term:1\"))", &env).unwrap(),
        Value::symbol(":error")
    );
    assert_eq!(
        eval_all("(cadr (get-prop \"reply-term:1\"))", &env).unwrap(),
        Value::Str("fixed node cannot be moved".to_string().into())
    );

    // :hold from a present child is refused.
    env.define(
        Rc::from("hold_msg"),
        sample_msg(
            "did:ma:alice",
            "did:ma:runtime#room",
            Value::list(vec![Value::symbol(":hold")]),
        ),
    );
    eval_all("(on-message hold_msg)", &env).unwrap();
    assert_eq!(
        eval_all("(car (get-prop \"reply-term:2\"))", &env).unwrap(),
        Value::symbol(":error")
    );
    assert_eq!(
        eval_all("(cadr (get-prop \"reply-term:2\"))", &env).unwrap(),
        Value::Str("fixed node cannot be held".to_string().into())
    );

    // :put from the current parent is refused.
    env.define(
        Rc::from("put_msg"),
        sample_msg(
            "did:ma:runtime#room",
            "did:ma:runtime#room",
            Value::list(vec![
                Value::symbol(":put"),
                Value::str("did:ma:runtime#vadsek"),
            ]),
        ),
    );
    eval_all("(on-message put_msg)", &env).unwrap();
    assert_eq!(
        eval_all("(car (get-prop \"reply-term:3\"))", &env).unwrap(),
        Value::symbol(":error")
    );
}

// ── Room `:where?` ────────────────────────────────────────────────────────

#[test]
fn room_where_routes_query_to_movable_actor() {
    let env = room_env();
    ma_scheme_actor::state::set_config(make_config("did:ma:runtime", "did:ma:runtime#room"));
    eval_all(r#"(test-thing-claim! "did:ma:runtime#lamp" "lamp")"#, &env).unwrap();

    env.define(
        Rc::from("msg"),
        sample_msg(
            "did:ma:alice",
            "did:ma:runtime#room",
            Value::list(vec![Value::symbol(":where?"), Value::str("lamp")]),
        ),
    );
    eval_all("(on-message msg)", &env).unwrap();

    assert_eq!(eval_int("(get-prop \"sent-count\")", &env), 1);
    assert_eq!(
        eval_str("(get-prop \"sent-target:1\")", &env),
        "did:ma:runtime#lamp"
    );
    assert_eq!(
        eval_all("(get-prop \"sent-term:1\")", &env).unwrap(),
        Value::list(vec![Value::symbol(":where?")])
    );
}

#[test]
fn room_where_reports_unknown_token() {
    let env = room_env();
    ma_scheme_actor::state::set_config(make_config("did:ma:runtime", "did:ma:runtime#room"));

    env.define(
        Rc::from("msg"),
        sample_msg(
            "did:ma:alice",
            "did:ma:runtime#room",
            Value::list(vec![Value::symbol(":where?"), Value::str("invisible")]),
        ),
    );
    eval_all("(on-message msg)", &env).unwrap();

    // Sends an error message back to the caller (not a reply).
    assert_eq!(eval_int("(get-prop \"sent-count\")", &env), 1);
    assert_eq!(
        eval_str("(get-prop \"sent-target:1\")", &env),
        "did:ma:alice"
    );
}

// ── Room `:recycle` ───────────────────────────────────────────────────────

#[test]
fn room_recycle_forwards_to_known_movable() {
    let env = room_env();
    ma_scheme_actor::state::set_config(make_config("did:ma:runtime", "did:ma:runtime#room"));
    eval_all(r#"(test-thing-claim! "did:ma:runtime#vase" "vase")"#, &env).unwrap();

    env.define(
        Rc::from("msg"),
        sample_msg(
            "did:ma:owner",
            "did:ma:runtime#room",
            Value::list(vec![Value::symbol(":recycle"), Value::str("vase")]),
        ),
    );
    eval_all("(on-message msg)", &env).unwrap();

    assert_eq!(eval_int("(get-prop \"sent-count\")", &env), 1);
    assert_eq!(
        eval_str("(get-prop \"sent-target:1\")", &env),
        "did:ma:runtime#vase"
    );
    assert_eq!(
        eval_all("(car (get-prop \"sent-term:1\"))", &env).unwrap(),
        Value::symbol(":recycle")
    );
    assert_eq!(
        eval_all("(car (get-prop \"reply-term:1\"))", &env).unwrap(),
        Value::symbol(":ok")
    );
}

#[test]
fn room_recycle_rejects_unknown_token() {
    let env = room_env();
    ma_scheme_actor::state::set_config(make_config("did:ma:runtime", "did:ma:runtime#room"));

    env.define(
        Rc::from("msg"),
        sample_msg(
            "did:ma:owner",
            "did:ma:runtime#room",
            Value::list(vec![Value::symbol(":recycle"), Value::str("ghost")]),
        ),
    );
    eval_all("(on-message msg)", &env).unwrap();

    assert_eq!(
        eval_all("(car (get-prop \"reply-term:1\"))", &env).unwrap(),
        Value::symbol(":error")
    );
}

// ── Room `:remove` ────────────────────────────────────────────────────────

#[test]
fn room_remove_owner_evicts_child_by_nick() {
    let env = room_env();
    ma_scheme_actor::state::set_config(make_config("did:ma:runtime", "did:ma:runtime#room"));
    eval_all(
        r#"
        (set-prop! "owner" "did:ma:owner")
        (test-agent-claim! "did:ma:runtime#bot" "bot")
        "#,
        &env,
    )
    .unwrap();

    env.define(
        Rc::from("msg"),
        sample_msg(
            "did:ma:owner",
            "did:ma:runtime#room",
            Value::list(vec![Value::symbol(":remove"), Value::str("bot")]),
        ),
    );
    eval_all("(on-message msg)", &env).unwrap();

    assert!(eval_bool("(not (child-ctx \"did:ma:runtime#bot\"))", &env));
    assert_eq!(
        eval_all("(car (get-prop \"reply-term:1\"))", &env).unwrap(),
        Value::symbol(":ok")
    );
}

#[test]
fn room_remove_owner_evicts_child_by_lowercase_nick_when_visible_label_is_mixed_case() {
    let env = room_env();
    ma_scheme_actor::state::set_config(make_config("did:ma:runtime", "did:ma:runtime#room"));
    eval_all(
        r#"
        (set-prop! "owner" "did:ma:owner")
        (test-agent-claim! "did:ma:runtime#duckie" "Duckie")
        "#,
        &env,
    )
    .unwrap();

    env.define(
        Rc::from("msg"),
        sample_msg(
            "did:ma:owner",
            "did:ma:runtime#room",
            Value::list(vec![Value::symbol(":remove"), Value::str("duckie")]),
        ),
    );
    eval_all("(on-message msg)", &env).unwrap();

    assert!(eval_bool(
        "(not (child-ctx \"did:ma:runtime#duckie\"))",
        &env
    ));
    assert_eq!(
        eval_all("(car (get-prop \"reply-term:1\"))", &env).unwrap(),
        Value::symbol(":ok")
    );
}

#[test]
fn room_remove_rejects_non_owner_and_missing_args() {
    let env = room_env();
    ma_scheme_actor::state::set_config(make_config("did:ma:runtime", "did:ma:runtime#room"));
    eval_all(r#"(set-prop! "owner" "did:ma:owner")"#, &env).unwrap();

    // Non-owner.
    env.define(
        Rc::from("msg"),
        sample_msg(
            "did:ma:stranger",
            "did:ma:runtime#room",
            Value::list(vec![Value::symbol(":remove"), Value::str("someone")]),
        ),
    );
    eval_all("(on-message msg)", &env).unwrap();

    assert_eq!(
        eval_all("(car (get-prop \"reply-term:1\"))", &env).unwrap(),
        Value::symbol(":error")
    );

    // No args.
    env.define(
        Rc::from("msg2"),
        sample_msg(
            "did:ma:owner",
            "did:ma:runtime#room",
            Value::list(vec![Value::symbol(":remove")]),
        ),
    );
    eval_all("(on-message msg2)", &env).unwrap();

    assert_eq!(
        eval_all("(car (get-prop \"reply-term:2\"))", &env).unwrap(),
        Value::symbol(":error")
    );
}

// ── Room `:thing` alias management ────────────────────────────────────────

#[test]
fn room_thing_alias_set_and_cleared_by_owner() {
    let env = room_env();
    ma_scheme_actor::state::set_config(make_config("did:ma:runtime", "did:ma:runtime#room"));
    eval_all(r#"(set-prop! "owner" "did:ma:owner")"#, &env).unwrap();
    eval_all(r#"(test-thing-claim! "did:ma:runtime#lamp" "lamp")"#, &env).unwrap();

    // Query existing alias.
    env.define(
        Rc::from("msg"),
        sample_msg(
            "did:ma:alice",
            "did:ma:runtime#room",
            Value::list(vec![Value::symbol(":thing"), Value::str("lamp")]),
        ),
    );
    eval_all("(on-message msg)", &env).unwrap();
    assert_eq!(
        eval_all("(car (get-prop \"reply-term:1\"))", &env).unwrap(),
        Value::symbol(":ok")
    );

    // Owner clears the alias.
    env.define(
        Rc::from("msg2"),
        sample_msg(
            "did:ma:owner",
            "did:ma:runtime#room",
            Value::list(vec![
                Value::symbol(":thing"),
                Value::str("lamp"),
                Value::str(""),
            ]),
        ),
    );
    eval_all("(on-message msg2)", &env).unwrap();
    assert_eq!(
        eval_all("(car (get-prop \"reply-term:2\"))", &env).unwrap(),
        Value::symbol(":ok")
    );
    assert!(eval_bool("(not (thing-ref \"lamp\"))", &env));
}

// ── Exit lock and message props ───────────────────────────────────────────

#[test]
fn exit_unlock_with_matching_secret_unlocks_for_everyone() {
    let env = exit_env();
    let mut config = make_config("did:ma:runtime", "did:ma:runtime#north-exit");
    config.insert("kind".to_string(), "/ma/passage/0.0.1".to_string());
    ma_scheme_actor::state::set_config(config);
    eval_all(
        r#"
        (set-prop! "endpoints" (list "did:ma:runtime#room" "did:ma:runtime#kitchen"))
        (set-prop! "locked"      "true")
        (set-prop! "lock-secret" "open sesame")
        "#,
        &env,
    )
    .unwrap();

    // Wrong secret: refused.
    env.define(
        Rc::from("msg"),
        sample_msg(
            "did:ma:alice",
            "did:ma:runtime#north-exit",
            Value::list(vec![Value::symbol(":unlock"), Value::str("wrong")]),
        ),
    );
    eval_all("(on-message msg)", &env).unwrap();
    assert_eq!(
        eval_all("(car (get-prop \"reply-term:1\"))", &env).unwrap(),
        Value::symbol(":error")
    );

    // Matching secret: the lock opens globally, for everyone; nothing traverses.
    env.define(
        Rc::from("msg2"),
        sample_msg(
            "did:ma:alice",
            "did:ma:runtime#north-exit",
            Value::list(vec![Value::symbol(":unlock"), Value::str("open sesame")]),
        ),
    );
    eval_all("(on-message msg2)", &env).unwrap();
    assert_eq!(
        eval_all("(car (get-prop \"reply-term:2\"))", &env).unwrap(),
        Value::symbol(":ok")
    );
    assert!(eval_bool("(not (locked?))", &env));
}

#[test]
fn exit_prop_nogo_msg_settable_by_source_room_or_owner() {
    let env = exit_env();
    let mut config = make_config("did:ma:runtime", "did:ma:runtime#north-exit");
    config.insert("kind".to_string(), "/ma/passage/0.0.1".to_string());
    ma_scheme_actor::state::set_config(config);
    eval_all(
        r#"
        (set-prop! "endpoints" (list "did:ma:runtime#room"))
        (set-prop! "owner" "did:ma:owner")
        "#,
        &env,
    )
    .unwrap();

    // Source room sets the refusal message.
    env.define(
        Rc::from("msg"),
        sample_msg(
            "did:ma:runtime#room",
            "did:ma:runtime#north-exit",
            Value::list(vec![
                Value::symbol(":prop"),
                Value::str("nogo_msg"),
                Value::str("None shall pass!"),
            ]),
        ),
    );
    eval_all("(on-message msg)", &env).unwrap();

    assert_eq!(
        eval_all("(get-prop \"reply-term:1\")", &env).unwrap(),
        Value::symbol(":ok")
    );
    assert_eq!(eval_str("(nogo-text)", &env), "None shall pass!");

    // The room owner (the avatar, a bare DID) may also set it directly.
    env.define(
        Rc::from("msg2"),
        sample_msg(
            "did:ma:owner",
            "did:ma:runtime#north-exit",
            Value::list(vec![
                Value::symbol(":prop"),
                Value::str("nogo_msg"),
                Value::str("Abandon hope"),
                Value::str("all ye"),
                Value::str("who enter"),
            ]),
        ),
    );
    eval_all("(on-message msg2)", &env).unwrap();

    assert_eq!(
        eval_all("(get-prop \"reply-term:2\")", &env).unwrap(),
        Value::symbol(":ok")
    );
    assert_eq!(
        eval_str("(nogo-text)", &env),
        "Abandon hope all ye who enter"
    );

    // A passer-by may not edit exit props.
    env.define(
        Rc::from("msg3"),
        sample_msg(
            "did:ma:intruder",
            "did:ma:runtime#north-exit",
            Value::list(vec![
                Value::symbol(":prop"),
                Value::str("nogo_msg"),
                Value::str("hacked"),
            ]),
        ),
    );
    eval_all("(on-message msg3)", &env).unwrap();

    assert_eq!(
        eval_all("(get-prop \"reply-term:3\")", &env).unwrap(),
        Value::list(vec![
            Value::symbol(":error"),
            Value::str("not authorised to edit props")
        ])
    );
    assert_eq!(
        eval_str("(nogo-text)", &env),
        "Abandon hope all ye who enter"
    );
}

// ── Exit `:lock` / `:unlock` ──────────────────────────────────────────────

#[test]
fn exit_lock_requires_source_room_and_unlock_requires_a_key() {
    let env = exit_env();
    let mut config = make_config("did:ma:runtime", "did:ma:runtime#north-exit");
    config.insert("kind".to_string(), "/ma/passage/0.0.1".to_string());
    ma_scheme_actor::state::set_config(config);
    eval_all(
        r#"(set-prop! "endpoints" (list "did:ma:runtime#room"))"#,
        &env,
    )
    .unwrap();

    // Source room may lock with a secret.
    env.define(
        Rc::from("msg"),
        sample_msg(
            "did:ma:runtime#room",
            "did:ma:runtime#north-exit",
            Value::list(vec![Value::symbol(":lock"), Value::str("open sesame")]),
        ),
    );
    eval_all("(on-message msg)", &env).unwrap();

    assert_eq!(
        eval_all("(car (get-prop \"reply-term:1\"))", &env).unwrap(),
        Value::symbol(":ok")
    );
    assert!(eval_bool("(locked?)", &env));
    assert_eq!(eval_str("(lock-secret)", &env), "open sesame");

    // Intruder may not lock.
    env.define(
        Rc::from("msg2"),
        sample_msg(
            "did:ma:intruder",
            "did:ma:runtime#north-exit",
            Value::list(vec![Value::symbol(":lock"), Value::str("intruder")]),
        ),
    );
    eval_all("(on-message msg2)", &env).unwrap();

    assert_eq!(
        eval_all("(car (get-prop \"reply-term:2\"))", &env).unwrap(),
        Value::symbol(":error")
    );
    assert!(eval_bool("(locked?)", &env));
    assert_eq!(eval_str("(lock-secret)", &env), "open sesame");

    // The source room has no bare unlock bypass: it presents the key too.
    env.define(
        Rc::from("msg3"),
        sample_msg(
            "did:ma:runtime#room",
            "did:ma:runtime#north-exit",
            Value::symbol(":unlock"),
        ),
    );
    eval_all("(on-message msg3)", &env).unwrap();

    assert_eq!(
        eval_all("(car (get-prop \"reply-term:3\"))", &env).unwrap(),
        Value::symbol(":error")
    );
    assert!(eval_bool("(locked?)", &env));

    // The stored secret opens it.
    env.define(
        Rc::from("msg4"),
        sample_msg(
            "did:ma:runtime#room",
            "did:ma:runtime#north-exit",
            Value::list(vec![Value::symbol(":unlock"), Value::str("open sesame")]),
        ),
    );
    eval_all("(on-message msg4)", &env).unwrap();

    assert_eq!(
        eval_all("(car (get-prop \"reply-term:4\"))", &env).unwrap(),
        Value::symbol(":ok")
    );
    assert!(eval_bool("(not (locked?))", &env));
}

#[test]
fn exit_lock_secret_lets_non_owner_unlock() {
    let env = exit_env();
    let mut config = make_config("did:ma:runtime", "did:ma:runtime#north-exit");
    config.insert("kind".to_string(), "/ma/passage/0.0.1".to_string());
    ma_scheme_actor::state::set_config(config);
    eval_all(
        r#"
        (set-prop! "endpoints" (list "did:ma:runtime#room" "did:ma:runtime#kitchen"))
        "#,
        &env,
    )
    .unwrap();

    // Source room locks with a secret.
    env.define(
        Rc::from("msg"),
        sample_msg(
            "did:ma:runtime#room",
            "did:ma:runtime#north-exit",
            Value::list(vec![Value::symbol(":lock"), Value::str("open sesame")]),
        ),
    );
    eval_all("(on-message msg)", &env).unwrap();

    assert_eq!(
        eval_all("(car (get-prop \"reply-term:1\"))", &env).unwrap(),
        Value::symbol(":ok")
    );
    assert!(eval_bool("(locked?)", &env));
    assert_eq!(eval_str("(lock-secret)", &env), "open sesame");

    // A traveller without the secret may not traverse.
    env.define(
        Rc::from("msg2"),
        sample_msg(
            "did:ma:traveller",
            "did:ma:runtime#north-exit",
            Value::list(vec![Value::symbol(":unlock"), Value::str("wrong")]),
        ),
    );
    eval_all("(on-message msg2)", &env).unwrap();

    assert_eq!(
        eval_all("(car (get-prop \"reply-term:2\"))", &env).unwrap(),
        Value::symbol(":error")
    );
    assert!(eval_bool("(locked?)", &env));

    // A traveller holding the secret unlocks the exit for everyone.
    env.define(
        Rc::from("msg3"),
        sample_msg(
            "did:ma:traveller",
            "did:ma:runtime#north-exit",
            Value::list(vec![Value::symbol(":unlock"), Value::str("open sesame")]),
        ),
    );
    eval_all("(on-message msg3)", &env).unwrap();

    assert_eq!(
        eval_all("(car (get-prop \"reply-term:3\"))", &env).unwrap(),
        Value::symbol(":ok")
    );
    assert!(eval_bool("(not (locked?))", &env));
}

#[test]
fn exit_bare_lock_preserves_existing_secret() {
    let env = exit_env();
    let mut config = make_config("did:ma:runtime", "did:ma:runtime#north-exit");
    config.insert("kind".to_string(), "/ma/passage/0.0.1".to_string());
    ma_scheme_actor::state::set_config(config);
    eval_all(
        r#"(set-prop! "endpoints" (list "did:ma:runtime#room"))"#,
        &env,
    )
    .unwrap();

    // Lock with a secret, then re-lock bare: the stored secret must survive.
    env.define(
        Rc::from("msg"),
        sample_msg(
            "did:ma:runtime#room",
            "did:ma:runtime#north-exit",
            Value::list(vec![Value::symbol(":lock"), Value::str("sesame")]),
        ),
    );
    eval_all("(on-message msg)", &env).unwrap();
    assert_eq!(eval_str("(lock-secret)", &env), "sesame");

    env.define(
        Rc::from("msg2"),
        sample_msg(
            "did:ma:runtime#room",
            "did:ma:runtime#north-exit",
            Value::symbol(":lock"),
        ),
    );
    eval_all("(on-message msg2)", &env).unwrap();

    assert_eq!(
        eval_all("(car (get-prop \"reply-term:2\"))", &env).unwrap(),
        Value::symbol(":ok")
    );
    assert!(eval_bool("(locked?)", &env));
    assert_eq!(eval_str("(lock-secret)", &env), "sesame");
}

// ── Exit `:locked?` ───────────────────────────────────────────────────────

#[test]
fn exit_locked_query_reflects_current_state() {
    let env = exit_env();
    ma_scheme_actor::state::set_config(make_config("did:ma:runtime", "did:ma:runtime#gate"));

    env.define(
        Rc::from("msg"),
        rpc_msg("did:ma:anyone", "did:ma:runtime#gate", ":locked?"),
    );
    eval_all("(on-message msg)", &env).unwrap();

    assert_eq!(
        eval_all("(car (cdr (get-prop \"reply-term:1\")))", &env).unwrap(),
        Value::str("false")
    );
}

// ── Exit `:where?` ────────────────────────────────────────────────────────

#[test]
fn exit_where_returns_its_parent_room() {
    let env = exit_env();
    let mut config = make_config("did:ma:runtime", "did:ma:runtime#north-exit");
    config.insert("kind".to_string(), "/ma/passage/0.0.1".to_string());
    ma_scheme_actor::state::set_config(config);
    eval_all(
        r#"(set-prop! "endpoints" (list "did:ma:runtime#room"))"#,
        &env,
    )
    .unwrap();

    env.define(
        Rc::from("msg"),
        rpc_msg("did:ma:anyone", "did:ma:runtime#north-exit", ":where?"),
    );
    eval_all("(on-message msg)", &env).unwrap();

    assert_eq!(
        eval_all("(car (cdr (get-prop \"reply-term:1\")))", &env).unwrap(),
        Value::str("did:ma:runtime#room")
    );
}

// ── Exit `:about` ─────────────────────────────────────────────────────────

#[test]
fn exit_about_returns_descriptive_text() {
    let env = exit_env();
    let mut config = make_config("did:ma:runtime", "did:ma:runtime#north-exit");
    config.insert("kind".to_string(), "/ma/passage/0.0.1".to_string());
    ma_scheme_actor::state::set_config(config);
    eval_all(
        r#"
        (set-prop! "name" "north")
        (set-prop! "endpoints" (list "did:ma:runtime#room" "did:ma:runtime#kitchen"))
        "#,
        &env,
    )
    .unwrap();

    env.define(
        Rc::from("msg"),
        rpc_msg("did:ma:anyone", "did:ma:runtime#north-exit", ":about"),
    );
    eval_all("(on-message msg)", &env).unwrap();

    let text = eval_str("(car (cdr (get-prop \"reply-term:1\")))", &env);
    assert!(
        text.contains("north"),
        "about text should mention the exit's name"
    );
    assert!(
        text.contains("did:ma:runtime#room"),
        "about text should mention the source room"
    );
    assert!(
        text.contains("did:ma:runtime#kitchen"),
        "about text should mention the destination room"
    );
}

// ── Exit `:message` ───────────────────────────────────────────────────────

#[test]
fn exit_message_source_room_can_update_leave_message() {
    let env = exit_env();
    let mut config = make_config("did:ma:runtime", "did:ma:runtime#north-exit");
    config.insert("kind".to_string(), "/ma/passage/0.0.1".to_string());
    ma_scheme_actor::state::set_config(config);
    eval_all(
        r#"(set-prop! "endpoints" (list "did:ma:runtime#room"))"#,
        &env,
    )
    .unwrap();

    env.define(
        Rc::from("msg"),
        sample_msg(
            "did:ma:runtime#room",
            "did:ma:runtime#north-exit",
            Value::list(vec![
                Value::symbol(":message"),
                Value::str("leave"),
                Value::str("You slip through a secret door."),
            ]),
        ),
    );
    eval_all("(on-message msg)", &env).unwrap();

    assert_eq!(
        eval_all("(car (get-prop \"reply-term:1\"))", &env).unwrap(),
        Value::symbol(":ok")
    );
    assert_eq!(
        eval_str("(get-prop \"leave_msg\")", &env),
        "You slip through a secret door."
    );
}

#[test]
fn exit_message_rejects_unknown_slot_and_non_source_caller() {
    let env = exit_env();
    let mut config = make_config("did:ma:runtime", "did:ma:runtime#north-exit");
    config.insert("kind".to_string(), "/ma/passage/0.0.1".to_string());
    ma_scheme_actor::state::set_config(config);
    eval_all(
        r#"(set-prop! "endpoints" (list "did:ma:runtime#room"))"#,
        &env,
    )
    .unwrap();

    // Unknown slot.
    env.define(
        Rc::from("msg"),
        sample_msg(
            "did:ma:runtime#room",
            "did:ma:runtime#north-exit",
            Value::list(vec![
                Value::symbol(":message"),
                Value::str("bogus"),
                Value::str("..."),
            ]),
        ),
    );
    eval_all("(on-message msg)", &env).unwrap();

    assert_eq!(
        eval_all("(car (get-prop \"reply-term:1\"))", &env).unwrap(),
        Value::symbol(":error")
    );

    // Non-source caller.
    env.define(
        Rc::from("msg2"),
        sample_msg(
            "did:ma:intruder",
            "did:ma:runtime#north-exit",
            Value::list(vec![
                Value::symbol(":message"),
                Value::str("leave"),
                Value::str("nope"),
            ]),
        ),
    );
    eval_all("(on-message msg2)", &env).unwrap();

    assert_eq!(
        eval_all("(car (get-prop \"reply-term:2\"))", &env).unwrap(),
        Value::symbol(":error")
    );
}

// ── Room entry blessings ──────────────────────────────────────────────────

#[test]
fn room_private_room_refuses_keyless_enter() {
    let env = room_env();
    let mut config = make_config("did:ma:runtime", "did:ma:runtime#room");
    config.insert("kind".to_string(), "/ma/room/0.0.1".to_string());
    ma_scheme_actor::state::set_config(config);
    eval_all(r#"(set-prop! "public" "false")"#, &env).unwrap();

    env.define(
        Rc::from("msg"),
        sample_msg(
            "did:ma:alice",
            "did:ma:runtime#room",
            Value::symbol(":enter"),
        ),
    );
    eval_all("(on-message msg)", &env).unwrap();

    assert_eq!(
        eval_all("(car (get-prop \"reply-term:1\"))", &env).unwrap(),
        Value::symbol(":error")
    );
    assert!(eval_bool("(not (map? (claim-ctx \"did:ma:alice\")))", &env));
}

#[test]
fn room_private_room_readmits_present_did_without_key() {
    let env = room_env();
    let mut config = make_config("did:ma:runtime", "did:ma:runtime#room");
    config.insert("kind".to_string(), "/ma/room/0.0.1".to_string());
    ma_scheme_actor::state::set_config(config);
    eval_all(
        r#"
        (set-prop! "public" "false")
        (test-did-presence! "did:ma:alice"
          (make-map "did" "did:ma:alice"
                    "parent" "did:ma:runtime#room"
                    "name" "Alice"
                    "nick" "Alice"
                    "description" "A visitor."
                    "rev" 1))
        "#,
        &env,
    )
    .unwrap();

    env.define(
        Rc::from("msg"),
        sample_msg(
            "did:ma:alice",
            "did:ma:runtime#room",
            Value::list(vec![Value::symbol(":enter"), Value::str("Alice")]),
        ),
    );
    eval_all("(on-message msg)", &env).unwrap();

    // Presence is the claim: the first-entry key was consumed, so a repeat
    // entry refreshes the existing child instead of being refused.
    assert_eq!(
        eval_all("(car (get-prop \"reply-term:1\"))", &env).unwrap(),
        Value::symbol(":ok")
    );
    assert_eq!(
        eval_str("(ctx-text (claim-ctx \"did:ma:alice\") \"nick\")", &env),
        "Alice"
    );
}

// ── stdlib.ma helpers ─────────────────────────────────────────────────────

#[test]
fn stdlib_join_words_concatenates_with_spaces() {
    let env = stdlib_env();
    assert_eq!(
        eval_str(r#"(join-words (list "hello" "world"))"#, &env),
        "hello world"
    );
    assert_eq!(eval_str(r#"(join-words (list "one"))"#, &env), "one");
    assert_eq!(eval_str(r#"(join-words '())"#, &env), "");
}

#[test]
fn stdlib_list_ref_at_picks_by_index() {
    let env = stdlib_env();
    assert_eq!(
        eval_all(r#"(list-ref-at (list "a" "b" "c") 0)"#, &env).unwrap(),
        Value::str("a")
    );
    assert_eq!(
        eval_all(r#"(list-ref-at (list "a" "b" "c") 2)"#, &env).unwrap(),
        Value::str("c")
    );
    assert_eq!(
        eval_all(r#"(list-ref-at (list "a" "b") 5)"#, &env).unwrap(),
        Value::Bool(false)
    );
    assert_eq!(
        eval_all(r#"(list-ref-at '() 0)"#, &env).unwrap(),
        Value::Bool(false)
    );
}

#[test]
fn stdlib_list_length_counts_elements() {
    let env = stdlib_env();
    assert_eq!(eval_int(r#"(list-length '())"#, &env), 0);
    assert_eq!(eval_int(r#"(list-length (list 1 2 3))"#, &env), 3);
}

#[test]
fn stdlib_ctx_shape_valid_requires_kind_parent_protocol() {
    let env = stdlib_env();

    // Valid ctx.
    assert!(eval_bool(
        r#"(ctx-shape-valid?
              (make-map "kind"     "thing"
                        "parent"   "did:ma:runtime#room"
                        "protocol" "/ma/thing/0.0.1"))"#,
        &env
    ));

    // Missing required fields are invalid.
    assert!(!eval_bool(
        r#"(ctx-shape-valid? (make-map "kind" "thing" "parent" "did:ma:runtime#room"))"#,
        &env
    ));
    assert!(!eval_bool(
        r#"(ctx-shape-valid? (make-map "kind" "unknown-kind" "parent" "x" "protocol" "/ma/thing/0.0.1"))"#,
        &env
    ));
    assert!(!eval_bool(r#"(ctx-shape-valid? (make-map))"#, &env));
}

#[test]
fn stdlib_actor_ctx_shape_requires_only_name() {
    let env = stdlib_env();

    // Full ctx with all optional fields is valid.
    assert!(eval_bool(
        r#"(actor-ctx-shape?
              (make-map "kind"        "thing"
                        "parent"      "did:ma:runtime#room"
                        "protocol"    "/ma/thing/0.0.1"
                        "name"        "Lamp"
                        "nick"        "lamp"
                        "description" "A warm desk lamp."))"#,
        &env
    ));

    // Only name — no nick or description — is still valid.
    assert!(eval_bool(
        r#"(actor-ctx-shape?
              (make-map "kind"     "thing"
                        "parent"   "did:ma:runtime#room"
                        "protocol" "/ma/thing/0.0.1"
                        "name"     "Lamp"))"#,
        &env
    ));

    // Missing name entirely is invalid.
    assert!(!eval_bool(
        r#"(actor-ctx-shape?
              (make-map "kind"        "thing"
                        "parent"      "did:ma:runtime#room"
                        "protocol"    "/ma/thing/0.0.1"
                        "nick"        "lamp"
                        "description" "A warm desk lamp."))"#,
        &env
    ));
}

#[test]
fn stdlib_unique_string_entries_deduplicates_preserving_order() {
    let env = stdlib_env();

    // string-entries uses cons so it reverses; unique-string-entries then deduplicates
    // in that reversed order → first unique from the end wins.
    assert_eq!(
        eval_all(
            r#"(unique-string-entries (list "a" "b" "a" "c" "b"))"#,
            &env
        )
        .unwrap(),
        Value::list(vec![Value::str("b"), Value::str("c"), Value::str("a")])
    );
    assert_eq!(
        eval_all(r#"(unique-string-entries '())"#, &env).unwrap(),
        Value::Nil
    );
    // Non-string entries are dropped.
    assert_eq!(
        eval_all(r#"(unique-string-entries (list "x" 42 "x"))"#, &env).unwrap(),
        Value::list(vec![Value::str("x")])
    );
}

#[test]
fn stdlib_non_empty_string_predicate() {
    let env = stdlib_env();
    assert!(eval_bool(r#"(non-empty-string? "hello")"#, &env));
    assert!(!eval_bool(r#"(non-empty-string? "")"#, &env));
    assert!(!eval_bool(r#"(non-empty-string? 42)"#, &env));
    assert!(!eval_bool(r#"(non-empty-string? #f)"#, &env));
}

#[test]
fn stdlib_list_append_concatenates_lists() {
    let env = stdlib_env();
    assert_eq!(
        eval_all(r#"(list-append (list 1 2) (list 3 4))"#, &env).unwrap(),
        Value::list(vec![
            Value::Int(1),
            Value::Int(2),
            Value::Int(3),
            Value::Int(4)
        ])
    );
    assert_eq!(
        eval_all(r#"(list-append '() (list 1))"#, &env).unwrap(),
        Value::list(vec![Value::Int(1)])
    );
    assert_eq!(
        eval_all(r#"(list-append (list 1) '())"#, &env).unwrap(),
        Value::list(vec![Value::Int(1)])
    );
}

#[test]
fn stdlib_arg_at_or_false_returns_element_or_false() {
    let env = stdlib_env();
    assert_eq!(
        eval_all(r#"(arg-at-or-false (list "a" "b") 0)"#, &env).unwrap(),
        Value::str("a")
    );
    assert_eq!(
        eval_all(r#"(arg-at-or-false (list "a" "b") 1)"#, &env).unwrap(),
        Value::str("b")
    );
    assert_eq!(
        eval_all(r#"(arg-at-or-false (list "a") 5)"#, &env).unwrap(),
        Value::Bool(false)
    );
}

// ── Ctx-text helper ───────────────────────────────────────────────────────

#[test]
fn stdlib_ctx_text_returns_string_or_false() {
    let env = stdlib_env();

    assert_eq!(
        eval_all(r#"(ctx-text (make-map "name" "Lamp") "name")"#, &env).unwrap(),
        Value::str("Lamp")
    );
    assert_eq!(
        eval_all(r#"(ctx-text (make-map) "name")"#, &env).unwrap(),
        Value::Bool(false)
    );
    // Non-string value yields false.
    assert_eq!(
        eval_all(r#"(ctx-text (make-map "n" 42) "n")"#, &env).unwrap(),
        Value::Bool(false)
    );
}

// ── Roll-call ─────────────────────────────────────────────────────────────
//
// `begin` opens an empty shadow map, every reporting child lands in it, and
// `end` swaps it in wholesale. A child that never reports is simply one that
// never reappeared in the new tree.

/// Room owned by `did:ma:owner`, holding Alice and Bob, with a `test-child-ctx`
/// helper for building the ctx a child sends back with `:parent`.
fn roll_call_env() -> Rc<ma_scheme_actor::env::Env> {
    let env = room_env();
    ma_scheme_actor::state::set_config(make_config("did:ma:runtime", "did:ma:runtime#room"));
    eval_all(
        r#"
        (set-prop! "owner" "did:ma:owner")
        (test-agent-claim! "did:ma:alice" "Alice")
        (test-agent-claim! "did:ma:bob" "Bob")
        (define (test-child-ctx actor nick)
          (make-map "actor" actor
                    "did" actor
                    "kind" "agent"
                    "protocol" "/ma/agent/0.0.1"
                    "parent" (canonical-actor (self))
                    "name" nick
                    "nick" nick
                    "description" "A test agent."))
        "#,
        &env,
    )
    .unwrap();
    env.define(
        Rc::from("owner_msg"),
        rpc_msg("did:ma:owner", "did:ma:runtime#room", ":roll-call"),
    );
    env.define(
        Rc::from("alice_msg"),
        rpc_msg("did:ma:alice", "did:ma:runtime#room", ":parent"),
    );
    env
}

fn has_child(env: &Rc<ma_scheme_actor::env::Env>, actor: &str) -> bool {
    eval_bool(&format!("(map-has-key? (children-map) \"{actor}\")"), env)
}

fn begin_roll_call(env: &Rc<ma_scheme_actor::env::Env>) {
    eval_all("((find-method :roll-call) (list \"begin\") owner_msg)", env).unwrap();
}

fn end_roll_call(env: &Rc<ma_scheme_actor::env::Env>) {
    eval_all("((find-method :roll-call) (list \"end\") owner_msg)", env).unwrap();
}

/// Alice reports, Bob stays silent, so only Alice survives the swap.
#[test]
fn roll_call_end_keeps_reporting_children_and_drops_silent_ones() {
    let env = roll_call_env();

    begin_roll_call(&env);
    assert!(eval_bool("(roll-call-active?)", &env));
    // Nothing is pruned until end.
    assert!(has_child(&env, "did:ma:alice"));
    assert!(has_child(&env, "did:ma:bob"));

    eval_all(
        r#"((find-method :parent) (list (test-child-ctx "did:ma:alice" "Alice")) alice_msg)"#,
        &env,
    )
    .unwrap();

    end_roll_call(&env);

    assert!(!eval_bool("(roll-call-active?)", &env));
    assert!(has_child(&env, "did:ma:alice"), "Alice reported in");
    assert!(!has_child(&env, "did:ma:bob"), "Bob never reported in");
}

/// The swap installs the ctx the child just sent, not the one already stored.
#[test]
fn roll_call_end_installs_freshly_reported_ctx() {
    let env = roll_call_env();
    assert_eq!(
        eval_str(r#"(ctx-text (child-ctx "did:ma:alice") "nick")"#, &env),
        "Alice"
    );

    begin_roll_call(&env);
    eval_all(
        r#"((find-method :parent) (list (test-child-ctx "did:ma:alice" "Trinity")) alice_msg)"#,
        &env,
    )
    .unwrap();
    end_roll_call(&env);

    assert_eq!(
        eval_str(r#"(ctx-text (child-ctx "did:ma:alice") "nick")"#, &env),
        "Trinity",
        "survivors carry the ctx reported during the roll-call, not stale state"
    );
}

/// Someone who arrives mid-window is captured by remember-child! and survives.
#[test]
fn roll_call_end_keeps_child_that_arrived_during_the_window() {
    let env = roll_call_env();

    begin_roll_call(&env);
    eval_all(r#"(test-agent-claim! "did:ma:carol" "Carol")"#, &env).unwrap();
    end_roll_call(&env);

    assert!(
        has_child(&env, "did:ma:carol"),
        "an arrival during the window must not be evicted by the swap"
    );
}

/// A child that reports and then leaves must not be resurrected by the swap.
#[test]
fn roll_call_end_does_not_resurrect_child_that_left_during_the_window() {
    let env = roll_call_env();

    begin_roll_call(&env);
    eval_all(
        r#"((find-method :parent) (list (test-child-ctx "did:ma:alice" "Alice")) alice_msg)"#,
        &env,
    )
    .unwrap();
    eval_all(r#"(forget-child! "did:ma:alice")"#, &env).unwrap();
    end_roll_call(&env);

    assert!(
        !has_child(&env, "did:ma:alice"),
        "a departure during the window must survive the swap"
    );
}

/// Nobody answering is a transport failure, not an empty room.
#[test]
fn roll_call_end_without_any_answers_keeps_the_live_children() {
    let env = roll_call_env();

    begin_roll_call(&env);
    end_roll_call(&env);

    assert!(has_child(&env, "did:ma:alice"));
    assert!(has_child(&env, "did:ma:bob"));
    assert!(!eval_bool("(roll-call-active?)", &env));
    let reply = eval_str("(car (cdr (get-prop \"reply-term:2\")))", &env);
    assert!(
        reply.contains("no answers"),
        "the caller should be told the swap was skipped, got {reply:?}"
    );
}

/// The runtime scheduler dispatches the timed end under its own fragment.
#[test]
fn roll_call_end_accepts_the_runtime_scheduler_as_caller() {
    let env = roll_call_env();
    begin_roll_call(&env);
    eval_all(
        r#"((find-method :parent) (list (test-child-ctx "did:ma:alice" "Alice")) alice_msg)"#,
        &env,
    )
    .unwrap();

    env.define(
        Rc::from("scheduler_msg"),
        rpc_msg(
            "did:ma:runtime#scheduler",
            "did:ma:runtime#room",
            ":roll-call",
        ),
    );
    eval_all(
        "((find-method :roll-call) (list \"end\") scheduler_msg)",
        &env,
    )
    .unwrap();

    assert!(!eval_bool("(roll-call-active?)", &env));
    assert!(has_child(&env, "did:ma:alice"));
    assert!(!has_child(&env, "did:ma:bob"));
}

/// A stranger may neither start nor end a roll-call.
#[test]
fn roll_call_rejects_unauthorised_caller() {
    let env = roll_call_env();
    env.define(
        Rc::from("stranger_msg"),
        rpc_msg("did:ma:mallory", "did:ma:runtime#room", ":roll-call"),
    );

    eval_all(
        "((find-method :roll-call) (list \"begin\") stranger_msg)",
        &env,
    )
    .unwrap();

    assert!(!eval_bool("(roll-call-active?)", &env));
    assert_eq!(
        eval_all("(car (get-prop \"reply-term:1\"))", &env).unwrap(),
        Value::symbol(":error")
    );
}

/// `begin 10` arrives from CBOR as an integer, and schedules a "10s" end.
#[test]
fn roll_call_begin_accepts_integer_seconds_and_schedules_the_end() {
    let env = roll_call_env();

    eval_all(
        "((find-method :roll-call) (list \"begin\" 10) owner_msg)",
        &env,
    )
    .unwrap();

    assert!(eval_bool("(roll-call-active?)", &env));
    // Children are pinged first; the scheduler request is the final send.
    let last = eval_str(
        "(get-prop (string-append \"sent-target:\" (number->string (get-prop \"sent-count\"))))",
        &env,
    );
    assert_eq!(last, "did:ma:runtime#scheduler");
    let spec = eval_str(
        "(car (cdr (cdr (get-prop (string-append \"sent-term:\" (number->string (get-prop \"sent-count\")))))))",
        &env,
    );
    assert_eq!(spec, "10s");
}

// ── Exits: creation via `:dig` ────────────────────────────────────────────

/// Digging an exit to an existing room must request one `/ma/passage/0.0.1` actor
/// with the deterministic exit fragment and NO per-entity behaviour (the kind
/// carries `exit.ma`). The generated init source must compile as a Scheme actor
/// program — this is exactly the payload the runtime evaluates on the freshly
/// created entity's first load, so a compile error here would make the exit
/// silently vanish even though `ma-create-actor` returned a DID-URL.
#[test]
fn room_dig_to_existing_room_creates_exit_with_compilable_init() {
    let env = room_env();
    ma_scheme_actor::state::set_config(make_config("did:ma:runtime", "did:ma:runtime#room"));
    eval_all(r#"(set-prop! "owner" "did:ma:owner")"#, &env).unwrap();

    env.define(
        Rc::from("msg"),
        rpc_msg("did:ma:owner", "did:ma:runtime#room", ":dig"),
    );
    eval_all(
        "((find-method :dig) (list \"north\" \"to\" \"did:ma:runtime#northroom\") msg)",
        &env,
    )
    .unwrap();

    // Exactly one actor creation was requested, of the exit kind.
    assert_eq!(eval_int("(get-prop \"created-count\")", &env), 1);
    assert_eq!(
        eval_str("(get-prop \"created-kind:1\")", &env),
        "/ma/passage/0.0.1"
    );

    // No per-entity behaviour: the kind's own `exit.ma` layer supplies it.
    assert_eq!(
        eval_str(
            "(if (get-prop \"created-behaviour:1\") \"given\" \"none\")",
            &env
        ),
        "none"
    );

    // Deterministic fragment: `passage-` + blake3(source room, direction).
    let expected_fragment = eval_str("(passage-fragment \"north\")", &env);
    assert!(expected_fragment.starts_with("passage-"));
    assert_eq!(
        eval_str("(get-prop \"created-fragment:1\")", &env),
        expected_fragment
    );

    // The init payload names both endpoints: this room as `src`, the target as `dst`.
    let init = eval_str("(get-prop \"created-init:1\")", &env);
    assert!(
        init.contains("(set-init-prop! \"endpoints\" (list \"did:ma:runtime#room\" \"did:ma:runtime#northroom\"))"),
        "init should name both endpoints, got: {init}"
    );

    // The exit is registered under its local name in the room's `exits` map.
    // Without `back` the dig is one-way: the destination is not asked to
    // register the passage. sent:1 is `:report-parent` to the new passage and
    // sent:2 is the `Dug …` print to the digger; there is no `:exit` mirror.
    let exit_did = eval_str("(exit-target \"north\")", &env);
    assert_eq!(exit_did, format!("did:ma:runtime#{expected_fragment}"));
    assert_eq!(eval_int("(get-prop \"sent-count\")", &env), 2);
    assert_eq!(eval_str("(get-prop \"sent-target:1\")", &env), exit_did);
    assert_eq!(
        eval_str("(get-prop \"sent-target:2\")", &env),
        "did:ma:owner"
    );

    // The init source compiles and lands the endpoints as real props on a fresh
    // exit actor — the same source the runtime evaluates on first load.
    let exit = exit_env();
    eval_all(&init, &exit).unwrap();
    assert!(eval_bool(
        "(equal? (get-prop \"endpoints\") (list \"did:ma:runtime#room\" \"did:ma:runtime#northroom\"))",
        &exit,
    ));
}

/// The room fragment and the exit fragment are derived from different inputs so
/// a source-room `:fill <direction>` can never collide the two.
#[test]
fn room_and_exit_fragments_are_distinct() {
    let env = room_env();
    ma_scheme_actor::state::set_config(make_config("did:ma:runtime", "did:ma:runtime#room"));
    let room = eval_str("(room-fragment \"north\")", &env);
    let passage = eval_str("(passage-fragment \"north\")", &env);
    assert!(room.starts_with("room-"));
    assert!(passage.starts_with("passage-"));
    assert_ne!(room, passage);
}

// ── Exits: read-only introspection ────────────────────────────────────────

/// Exercise the exit introspection verbs against a real exit environment.
///
/// This is the check the isolated per-actor tests cannot make: the exit builds
/// the bless ctx and the room consumes it, and the room builds the reply term
/// and the exit consumes it. A field-name or arity drift on either side is what
/// makes `go <direction>` time out in a running world, so it is asserted here.

// ── Passage lock key and the global owner key ─────────────────────────────

/// Digging a brand-new room mints the passage's 6-digit lock key, stashes it
/// for the exit that child-alive will install, and tells the digger
/// (`Dug <dir> to <room> with key <key>`).
#[test]
fn room_dig_new_room_reports_its_lock_key() {
    let env = room_env();
    ma_scheme_actor::state::set_config(make_config("did:ma:runtime", "did:ma:runtime#room"));
    eval_all(r#"(set-prop! "owner" "did:ma:owner")"#, &env).unwrap();

    env.define(
        Rc::from("msg"),
        sample_msg("did:ma:owner", "did:ma:runtime#room", Value::symbol(":dig")),
    );
    eval_all("((find-method :dig) (list \"north\") msg)", &env).unwrap();

    // The new ROOM was requested; its init carries no key (the key is the
    // passage's, not the room's).
    assert_eq!(
        eval_str("(get-prop \"created-kind:1\")", &env),
        "/ma/room/0.0.1"
    );
    let room_init = eval_str("(get-prop \"created-init:1\")", &env);
    assert!(
        !room_init.contains("lock-secret") && !room_init.contains("\"key\""),
        "room init must not carry the passage key, got: {room_init}"
    );
    assert!(
        !room_init.contains("(set-init-prop! \"exits\""),
        "a plain dig is one-way and must not install a return exit, got: {room_init}"
    );
    assert!(
        room_init.contains("(set-init-prop! \"public\" \"false\")"),
        "a newly dug room must start under construction, got: {room_init}"
    );
    assert!(
        room_init.contains("(set-init-prop! \"owner\" \"did:ma:owner\")"),
        "a dug room is born owned by its digger, got: {room_init}"
    );

    // The lock key is stashed until child-alive installs the exit.
    assert_eq!(
        eval_str("(get-prop \"pending-new-room-lock-key:north\")", &env),
        "42"
    );

    // The digger is told the key.
    assert_eq!(
        eval_str("(get-prop \"sent-target:1\")", &env),
        "did:ma:owner"
    );
    assert_eq!(
        eval_all("(car (get-prop \"sent-term:1\"))", &env).unwrap(),
        Value::symbol(":print")
    );
    let text = eval_str("(car (cdr (get-prop \"sent-term:1\")))", &env);
    assert!(text.starts_with("Dug north to room-"), "got: {text}");
    assert!(text.ends_with("with key 42"), "got: {text}");

    // The exit installed from that key carries it as `lock-secret`.
    eval_all(
        "(create-exit! \"north\" \"did:ma:runtime#northroom\" \"42\")",
        &env,
    )
    .unwrap();
    let exit_init = eval_str("(get-prop \"created-init:2\")", &env);
    assert!(
        exit_init.contains("(set-init-prop! \"lock-secret\" \"42\")"),
        "exit init should carry the lock key, got: {exit_init}"
    );
}

/// The far room names the shared passage with the `back` direction, not the
/// source room's word: `dig north to <room> back south` is `north` here and
/// `south` there. The trailing `back` word must not leak into the room name.
#[test]
fn room_dig_to_existing_room_uses_supplied_return_direction() {
    let env = room_env();
    ma_scheme_actor::state::set_config(make_config("did:ma:runtime", "did:ma:runtime#room"));
    eval_all(r#"(set-prop! "owner" "did:ma:owner")"#, &env).unwrap();

    env.define(
        Rc::from("msg"),
        rpc_msg("did:ma:owner", "did:ma:runtime#room", ":dig"),
    );
    eval_all(
        "((find-method :dig) (list \"north\" \"to\" \"did:ma:runtime#cellar\" \"back\" \"south\") msg)",
        &env,
    )
    .unwrap();

    let exit_did = eval_str("(exit-target \"north\")", &env);
    assert!(
        exit_did.starts_with("did:ma:runtime#passage-"),
        "got: {exit_did}"
    );

    // sent:1 is `:report-parent` to root; sent:2 is the `:exit` mirror.
    assert_eq!(
        eval_str("(get-prop \"sent-target:2\")", &env),
        "did:ma:runtime#cellar"
    );
    assert_eq!(
        eval_all("(car (get-prop \"sent-term:2\"))", &env).unwrap(),
        Value::symbol(":exit")
    );
    assert_eq!(
        eval_str(
            "(ctx-text (statement-payload (signed-statement (car (cdr (get-prop \"sent-term:2\"))))) \"name\")",
            &env
        ),
        "south"
    );
    assert_eq!(
        eval_str(
            "(ctx-text (statement-payload (signed-statement (car (cdr (get-prop \"sent-term:2\"))))) \"passage\")",
            &env
        ),
        exit_did.clone()
    );
}

/// A dug room is created with its return exit already installed under the
/// explicit `back` name. The destination's owner cannot accept the source
/// room's far-side `:exit` request (the sender is the source room, not the
/// owner), so `back` is what makes the new passage two-way.
#[test]
fn room_dig_new_room_init_installs_supplied_return_direction() {
    let env = room_env();
    ma_scheme_actor::state::set_config(make_config("did:ma:runtime", "did:ma:runtime#room"));
    eval_all(r#"(set-prop! "owner" "did:ma:owner")"#, &env).unwrap();

    env.define(
        Rc::from("msg"),
        rpc_msg("did:ma:owner", "did:ma:runtime#room", ":dig"),
    );
    eval_all(
        "((find-method :dig) (list \"north\" \"to\" \"Cellar\" \"back\" \"south\") msg)",
        &env,
    )
    .unwrap();

    assert_eq!(
        eval_str("(get-prop \"pending-new-room-target-name:north\")", &env),
        "Cellar",
        "`back` must not be folded into the room name"
    );

    let room_init = eval_str("(get-prop \"created-init:1\")", &env);
    let passage = format!(
        "did:ma:runtime#{}",
        eval_str("(passage-fragment \"north\")", &env)
    );
    assert!(
        room_init.contains(&format!(
            "(set-init-prop! \"exits\" (make-map \"south\" \"{passage}\"))"
        )),
        "the dug room's init should carry the return exit, got: {room_init}"
    );

    let target = eval_str("(get-prop \"pending-new-room:north\")", &env);
    let nonce = eval_str("(get-prop \"pending-new-room-nonce:north\")", &env);
    env.define(
        Rc::from("msg"),
        sample_msg(&target, "did:ma:runtime#room", Value::Nil),
    );
    eval_all(
        &format!(
            "(handle-child-alive! msg (list \"{target}\" \"/ma/room/0.0.1\" \"{nonce}\" \"north\"))"
        ),
        &env,
    )
    .unwrap();

    // sent:1 is the `Dug …` print; child-alive then creates the passage and
    // sends it `:report-parent` (sent:2). The destination's own init already
    // installed the exit, so no `:exit` mirror is sent.
    assert_eq!(eval_int("(get-prop \"sent-count\")", &env), 2);

    // The generated init really installs a usable local exit.
    let room = room_env();
    let mut config = make_config("did:ma:runtime", "did:ma:runtime#room-child");
    config.insert("parent".to_string(), "did:ma:runtime#room".to_string());
    ma_scheme_actor::state::set_config(config);
    eval_all(&room_init, &room).unwrap();
    assert_eq!(eval_str("(exit-target \"south\")", &room), passage);
}

/// `back` is the explicit two-way switch for an existing-room dig too. The
/// signed `:exit` request is only sent when `back` is given.
#[test]
fn room_dig_to_existing_room_is_one_way_without_back() {
    let env = room_env();
    ma_scheme_actor::state::set_config(make_config("did:ma:runtime", "did:ma:runtime#room"));
    eval_all(r#"(set-prop! "owner" "did:ma:owner")"#, &env).unwrap();

    env.define(
        Rc::from("msg"),
        rpc_msg("did:ma:owner", "did:ma:runtime#room", ":dig"),
    );
    eval_all(
        "((find-method :dig) (list \"north\" \"to\" \"did:ma:runtime#neighbour\") msg)",
        &env,
    )
    .unwrap();

    let exit_did = eval_str("(exit-target \"north\")", &env);
    assert!(eval_bool("(is-did-url? (exit-target \"north\"))", &env));
    assert_eq!(eval_str("(get-prop \"sent-target:1\")", &env), exit_did);
    assert_eq!(eval_int("(get-prop \"sent-count\")", &env), 2);
    assert_eq!(
        eval_str("(get-prop \"sent-target:2\")", &env),
        "did:ma:owner"
    );
    assert_eq!(
        eval_all("(car (get-prop \"sent-term:2\"))", &env).unwrap(),
        Value::symbol(":print")
    );
}

/// A far-side two-way dig (`back`) sends a signed `:exit` request. A public
/// room accepts it even when owned by someone else; a private owned room
/// accepts only its owner's direct bind.
#[test]
fn room_exit_request_depends_on_destination_policy() {
    let signed_request = |env: &Rc<ma_scheme_actor::env::Env>| {
        eval_all(
            r#"
            (set! mock-signer "did:ma:runtime#room-a")
            (define request
              (sign (make-map "exit" "passage"
                              "name" "south"
                              "passage" "did:ma:runtime#passage-x"
                              "destination" "did:ma:runtime#room-b"
                              "requestedAt" 0
                              "expiresAt" 100)))
            (set! mock-signer #f)
            request
            "#,
            env,
        )
        .unwrap()
    };

    let public = room_env();
    ma_scheme_actor::state::set_config(make_config("did:ma:runtime", "did:ma:runtime#room-b"));
    eval_all(r#"(set-prop! "owner" "did:ma:owner")"#, &public).unwrap();
    public.define(
        Rc::from("msg"),
        sample_msg(
            "did:ma:runtime#room-a",
            "did:ma:runtime#room-b",
            Value::list(vec![Value::symbol(":exit"), signed_request(&public)]),
        ),
    );
    eval_all("(on-message msg)", &public).unwrap();
    assert_eq!(
        eval_str("(exit-target \"south\")", &public),
        "did:ma:runtime#passage-x"
    );
    assert_eq!(
        eval_all("(get-prop \"reply-term:1\")", &public).unwrap(),
        Value::symbol(":ok")
    );

    let private = room_env();
    ma_scheme_actor::state::set_config(make_config("did:ma:runtime", "did:ma:runtime#room-b"));
    eval_all(
        r#"(set-prop! "owner" "did:ma:owner") (set-prop! "public" "false")"#,
        &private,
    )
    .unwrap();
    private.define(
        Rc::from("msg"),
        sample_msg(
            "did:ma:runtime#room-a",
            "did:ma:runtime#room-b",
            Value::list(vec![Value::symbol(":exit"), signed_request(&private)]),
        ),
    );
    eval_all("(on-message msg)", &private).unwrap();
    assert!(!eval_bool("(exit-target \"south\")", &private));
    assert_eq!(
        eval_all("(get-prop \"reply-term:1\")", &private).unwrap(),
        Value::list(vec![
            Value::symbol(":error"),
            Value::str("only the owner may register an exit"),
        ])
    );
}

/// `dig <passage-did-url> <name>` renames an existing local exit in place:
/// the old local name is dropped and the passage is listed exactly once.
#[test]
fn room_dig_with_passage_did_renames_local_exit() {
    let env = room_env();
    ma_scheme_actor::state::set_config(make_config("did:ma:runtime", "did:ma:runtime#room"));
    eval_all(r#"(set-prop! "owner" "did:ma:owner")"#, &env).unwrap();
    eval_all(
        r#"(set-prop! "exits" (make-map "down" "did:ma:runtime#passage-x"))"#,
        &env,
    )
    .unwrap();

    env.define(
        Rc::from("msg"),
        rpc_msg("did:ma:owner", "did:ma:runtime#room", ":dig"),
    );
    eval_all(
        "((find-method :dig) (list \"did:ma:runtime#passage-x\" \"up\") msg)",
        &env,
    )
    .unwrap();

    assert_eq!(
        eval_str("(exit-target \"up\")", &env),
        "did:ma:runtime#passage-x"
    );
    assert!(
        !eval_bool("(map-has-key? (exits-map) \"down\")", &env),
        "the passage's previous local name must be dropped"
    );
    assert_eq!(eval_int("(list-length (exit-directions))", &env), 1);
}

/// A private room admits `:enter { secret }` when the secret is the runtime's
/// global owner key, even for a caller who does not own the room.
#[test]
fn room_private_room_admits_with_global_key() {
    let env = room_env();
    let mut config = make_config("did:ma:runtime", "did:ma:runtime#room");
    config.insert("global_key".to_string(), "sekrit".to_string());
    ma_scheme_actor::state::set_config(config);
    eval_all(r#"(set-prop! "public" "false")"#, &env).unwrap();

    env.define(
        Rc::from("msg"),
        sample_msg(
            "did:ma:stranger",
            "did:ma:runtime#room",
            Value::list(vec![
                Value::symbol(":enter"),
                eval_all(
                    r#"(make-map "key" "sekrit" "name" "Eve" "nick" "Eve")"#,
                    &env,
                )
                .unwrap(),
            ]),
        ),
    );
    eval_all("(on-message msg)", &env).unwrap();

    assert!(eval_bool("(map? (claim-ctx \"did:ma:stranger\"))", &env));
}

/// A private room still belongs to its owner: the owner may enter directly
/// without the room being made public, while a stranger is refused.
#[test]
fn room_private_room_admits_its_owner() {
    let env = room_env();
    ma_scheme_actor::state::set_config(make_config("did:ma:runtime", "did:ma:runtime#room"));
    eval_all(
        r#"
        (set-prop! "owner" "did:ma:owner")
        (set-prop! "public" "false")
        "#,
        &env,
    )
    .unwrap();

    env.define(
        Rc::from("stranger-msg"),
        sample_msg(
            "did:ma:stranger",
            "did:ma:runtime#room",
            Value::list(vec![Value::symbol(":enter")]),
        ),
    );
    eval_all("(on-message stranger-msg)", &env).unwrap();
    assert_eq!(
        eval_all("(get-prop \"reply-term:1\")", &env).unwrap(),
        Value::list(vec![
            Value::symbol(":error"),
            Value::str("this room is not public; a key is required"),
        ])
    );

    env.define(
        Rc::from("owner-msg"),
        sample_msg(
            "did:ma:owner",
            "did:ma:runtime#room",
            Value::list(vec![Value::symbol(":enter")]),
        ),
    );
    eval_all("(on-message owner-msg)", &env).unwrap();
    assert!(eval_bool("(map? (claim-ctx \"did:ma:owner\"))", &env));
}

/// A private room admits its owner through a passage approval too, not only by
/// direct entry: ownership is the admission rule while the room is under
/// construction. A stranger is still refused, even when the passage is listed
/// in the room's `exits` map (registration is not admission).
#[test]
fn room_private_room_admits_its_owner_through_a_passage() {
    let env = room_env();
    ma_scheme_actor::state::set_config(make_config("did:ma:runtime", "did:ma:runtime#room-b"));
    eval_all(
        r#"
        (set-prop! "owner" "did:ma:owner")
        (set-prop! "public" "false")
        (set-prop! "exits" (make-map "north" "did:ma:runtime#passage-x"))
        (set! mock-signer "did:ma:owner")
        (define intent
          (sign (make-map "intent" "traverse"
                          "did" "did:ma:owner"
                          "source" "did:ma:runtime#room-a"
                          "passage" "did:ma:runtime#passage-x"
                          "traverseId" "tid-1"
                          "issuedAt" 0
                          "expiresAt" 100)))
        (set! mock-signer "did:ma:runtime#room-a")
        (define attestation
          (sign (make-map "location" "did:ma:runtime#room-a"
                          "checkedAt" 0
                          "child" (make-map "actor" "did:ma:owner"
                                            "kind" "agent"
                                            "parent" "did:ma:runtime#room-a")
                          "intent" intent)))
        (set! mock-signer "did:ma:runtime#passage-x")
        (define approval
          (sign (make-map "destination" "did:ma:runtime#room-b"
                          "checkedAt" 0
                          "expiresAt" 100
                          "nonce" "nonce-1"
                          "attestation" attestation
                          "texts" (make-map))))
        (set! mock-signer #f)
        "#,
        &env,
    )
    .unwrap();

    env.define(
        Rc::from("msg"),
        sample_msg(
            "did:ma:runtime#passage-x",
            "did:ma:runtime#room-b",
            Value::list(vec![
                Value::symbol(":enter"),
                eval_all("approval", &env).unwrap(),
            ]),
        ),
    );
    eval_all("(on-message msg)", &env).unwrap();

    // The private admission rule is ownership, not a blanket opening: a
    // registered exit is presentation, never entry.
    assert_eq!(
        eval_str("(traversal-admission-error \"did:ma:stranger\")", &env),
        "this room is private; no admission rule accepts the passage"
    );
    assert!(eval_bool("(map? (claim-ctx \"did:ma:owner\"))", &env));
    assert_eq!(
        eval_all("(car (get-prop \"reply-term:1\"))", &env).unwrap(),
        Value::symbol(":ok")
    );
}

/// A private room's refusal reaches the passage as a structured error carrying
/// the traversal's `traverseId`, so the passage can relay it to the traveller.
/// A bare text reply leaves the client waiting forever.
#[test]
fn room_private_room_refusal_carries_the_traverse_id() {
    let env = room_env();
    ma_scheme_actor::state::set_config(make_config("did:ma:runtime", "did:ma:runtime#room-b"));
    eval_all(
        r#"
        (set-prop! "owner" "did:ma:owner")
        (set-prop! "public" "false")
        (set! mock-signer "did:ma:stranger")
        (define intent
          (sign (make-map "intent" "traverse"
                          "did" "did:ma:stranger"
                          "source" "did:ma:runtime#room-a"
                          "passage" "did:ma:runtime#passage-x"
                          "traverseId" "tid-2"
                          "issuedAt" 0
                          "expiresAt" 100)))
        (set! mock-signer "did:ma:runtime#room-a")
        (define attestation
          (sign (make-map "location" "did:ma:runtime#room-a"
                          "checkedAt" 0
                          "child" (make-map "actor" "did:ma:stranger"
                                            "kind" "agent"
                                            "parent" "did:ma:runtime#room-a")
                          "intent" intent)))
        (set! mock-signer "did:ma:runtime#passage-x")
        (define approval
          (sign (make-map "destination" "did:ma:runtime#room-b"
                          "checkedAt" 0
                          "expiresAt" 100
                          "nonce" "nonce-2"
                          "attestation" attestation
                          "texts" (make-map))))
        (set! mock-signer #f)
        "#,
        &env,
    )
    .unwrap();

    env.define(
        Rc::from("msg"),
        sample_msg(
            "did:ma:runtime#passage-x",
            "did:ma:runtime#room-b",
            Value::list(vec![
                Value::symbol(":enter"),
                eval_all("approval", &env).unwrap(),
            ]),
        ),
    );
    eval_all("(on-message msg)", &env).unwrap();

    assert_eq!(
        eval_all("(car (get-prop \"reply-term:1\"))", &env).unwrap(),
        Value::symbol(":error")
    );
    assert_eq!(
        eval_str(
            "(ctx-text (car (cdr (get-prop \"reply-term:1\"))) \"traverseId\")",
            &env
        ),
        "tid-2"
    );
    assert_eq!(
        eval_str(
            "(ctx-text (car (cdr (get-prop \"reply-term:1\"))) \"reason\")",
            &env
        ),
        "this room is private; no admission rule accepts the passage"
    );
    // The refusal goes to the passage and never carries the room's address.
    assert!(!eval_bool(
        "(map-has-key? (car (cdr (get-prop \"reply-term:1\"))) \"destination\")",
        &env
    ));
}

/// The passage relays a structured destination refusal to the traveller by
/// `traverseId`, so a private room's refusal is visible instead of silent.
#[test]
fn passage_relays_a_destination_refusal_to_the_traveller() {
    let env = exit_env();
    ma_scheme_actor::state::set_config(make_config("did:ma:runtime", "did:ma:runtime#passage-x"));
    eval_all(
        r#"
        (set-prop! "endpoints" (list "did:ma:runtime#room-a" "did:ma:runtime#room-b"))
        (set! mock-signer "did:ma:stranger")
        (define intent
          (sign (make-map "intent" "traverse"
                          "did" "did:ma:stranger"
                          "source" "did:ma:runtime#room-a"
                          "passage" "did:ma:runtime#passage-x"
                          "traverseId" "tid-2"
                          "issuedAt" 0
                          "expiresAt" 100)))
        (set! mock-signer #f)
        (set! traversal-records
          (make-map "did:ma:stranger"
            (make-map "intent" intent
                      "location" "did:ma:runtime#room-a"
                      "destination" "did:ma:runtime#room-b"
                      "updatedAt" 0
                      "expiresAt" 100)))
        "#,
        &env,
    )
    .unwrap();

    env.define(
        Rc::from("msg"),
        sample_msg(
            "did:ma:runtime#room-b",
            "did:ma:runtime#passage-x",
            Value::list(vec![
                Value::symbol(":error"),
                eval_all(
                    r#"(make-map "traverseId" "tid-2" "reason" "this room is private; no admission rule accepts the passage")"#,
                    &env,
                )
                .unwrap(),
            ]),
        ),
    );
    eval_all("(on-message msg)", &env).unwrap();

    assert_eq!(
        eval_str("(get-prop \"sent-target:1\")", &env),
        "did:ma:stranger"
    );
    assert_eq!(
        eval_str(
            "(ctx-text (car (cdr (get-prop \"sent-term:1\"))) \"traverseId\")",
            &env
        ),
        "tid-2"
    );
    assert_eq!(
        eval_str(
            "(ctx-text (car (cdr (get-prop \"sent-term:1\"))) \"reason\")",
            &env
        ),
        "this room is private; no admission rule accepts the passage"
    );
    // The relay identifies the traversal, not the destination room.
    assert!(!eval_bool(
        "(map-has-key? (car (cdr (get-prop \"sent-term:1\"))) \"destination\")",
        &env
    ));
}

/// A locked exit may be opened with the runtime global key, not just its own
/// lock secret.
#[test]
fn exit_unlock_accepts_global_key() {
    let env = exit_env();
    let mut config = make_config("did:ma:runtime", "did:ma:runtime#north-exit");
    config.insert("kind".to_string(), "/ma/passage/0.0.1".to_string());
    config.insert("global_key".to_string(), "master".to_string());
    ma_scheme_actor::state::set_config(config);
    eval_all(
        r#"
        (set-prop! "endpoints" (list "did:ma:runtime#room" "did:ma:runtime#kitchen"))
        (set-prop! "locked" "true")
        (set-prop! "lock-secret" "local")
        "#,
        &env,
    )
    .unwrap();

    env.define(
        Rc::from("msg"),
        sample_msg(
            "did:ma:stranger",
            "did:ma:runtime#north-exit",
            Value::list(vec![Value::symbol(":unlock"), Value::str("master")]),
        ),
    );
    eval_all("(on-message msg)", &env).unwrap();

    assert!(!eval_bool("(locked?)", &env));
    assert_eq!(
        eval_all("(car (get-prop \"reply-term:1\"))", &env).unwrap(),
        Value::symbol(":ok")
    );
}

// ── The COSE traversal protocol ───────────────────────────────────────────

#[test]
fn cose_traversal_end_to_end() {
    // 1. The agent signs an intent and sends it to its source room.
    let agent = agent_env();
    ma_scheme_actor::state::set_config(make_config("did:ma:runtime", "did:ma:runtime#duckie"));
    agent.define(
        Rc::from("msg"),
        sample_msg(
            "did:ma:owner",
            "did:ma:runtime#duckie",
            Value::symbol(":wander"),
        ),
    );
    eval_all(
        r#"
        (set-prop! "parent" "did:ma:runtime#room-a")
        (set-prop! "parent-ctx" (make-map "kind" "room"
                                          "exits" (make-map "north" "did:ma:runtime#passage-x")))
        "#,
        &agent,
    )
    .unwrap();
    eval_all("((find-method :wander) '() msg)", &agent).unwrap();
    let intent = eval_all("(car (cdr (get-prop \"sent-term:1\")))", &agent).unwrap();

    // 2. Room A attests the agent's presence and forwards the attestation.
    let room_a = room_env();
    ma_scheme_actor::state::set_config(make_config("did:ma:runtime", "did:ma:runtime#room-a"));
    eval_all(
        r#"
        (set-prop! "public" "true")
        (set-prop! "exits" (make-map "north" "did:ma:runtime#passage-x"))
        (test-agent-claim! "did:ma:runtime#duckie" "Duckie")
        "#,
        &room_a,
    )
    .unwrap();
    room_a.define(
        Rc::from("msg"),
        sample_msg(
            "did:ma:runtime#duckie",
            "did:ma:runtime#room-a",
            Value::list(vec![Value::symbol(":leave"), intent]),
        ),
    );
    eval_all("(on-message msg)", &room_a).unwrap();
    let attestation = eval_all("(car (cdr (get-prop \"sent-term:1\")))", &room_a).unwrap();

    // 3. The passage verifies the attestation and enters the other endpoint.
    let passage = exit_env();
    ma_scheme_actor::state::set_config(make_config("did:ma:runtime", "did:ma:runtime#passage-x"));
    eval_all(
        r#"(set-prop! "endpoints" (list "did:ma:runtime#room-a" "did:ma:runtime#room-b"))"#,
        &passage,
    )
    .unwrap();
    passage.define(
        Rc::from("msg"),
        sample_msg(
            "did:ma:runtime#room-a",
            "did:ma:runtime#passage-x",
            Value::list(vec![Value::symbol(":traverse"), attestation]),
        ),
    );
    eval_all("(on-message msg)", &passage).unwrap();
    let approval = eval_all("(car (cdr (get-prop \"sent-term:1\")))", &passage).unwrap();

    // 4. Room B verifies the approval, commits, and signs the commit.
    let room_b = room_env();
    ma_scheme_actor::state::set_config(make_config("did:ma:runtime", "did:ma:runtime#room-b"));
    eval_all(r#"(set-prop! "public" "true")"#, &room_b).unwrap();
    room_b.define(
        Rc::from("msg"),
        sample_msg(
            "did:ma:runtime#passage-x",
            "did:ma:runtime#room-b",
            Value::list(vec![Value::symbol(":enter"), approval]),
        ),
    );
    eval_all("(on-message msg)", &room_b).unwrap();
    let commit = eval_all("(car (cdr (get-prop \"reply-term:1\")))", &room_b).unwrap();

    // 5. The passage verifies the commit, removes the source, and relays the
    //    committed ctx and commit to the traveller.
    ma_scheme_actor::state::set_config(make_config("did:ma:runtime", "did:ma:runtime#passage-x"));
    eval_all("(set-prop! \"sent-count\" 0)", &passage).unwrap();
    passage.define(
        Rc::from("commit-msg"),
        sample_msg(
            "did:ma:runtime#room-b",
            "did:ma:runtime#passage-x",
            Value::list(vec![Value::symbol(":ok"), commit]),
        ),
    );
    eval_all("(on-message commit-msg)", &passage).unwrap();
    let leave_approval = eval_all("(car (cdr (get-prop \"sent-term:1\")))", &passage).unwrap();
    let child_term = eval_all("(get-prop \"sent-term:2\")", &passage).unwrap();

    // 6. Room A removes the traveller on the passage's approval.
    ma_scheme_actor::state::set_config(make_config("did:ma:runtime", "did:ma:runtime#room-a"));
    eval_all(
        r#"
        (set-prop! "exits" (make-map "north" "did:ma:runtime#passage-x"))
        (test-agent-claim! "did:ma:runtime#duckie" "Duckie")
        (set-prop! "reply-count" 0)
        "#,
        &room_a,
    )
    .unwrap();
    room_a.define(
        Rc::from("leave-msg"),
        sample_msg(
            "did:ma:runtime#passage-x",
            "did:ma:runtime#room-a",
            Value::list(vec![Value::symbol(":leave"), leave_approval]),
        ),
    );
    eval_all("(on-message leave-msg)", &room_a).unwrap();
    assert_eq!(
        eval_all("(get-prop \"reply-term:1\")", &room_a).unwrap(),
        Value::symbol(":ok")
    );
    assert!(!eval_bool(
        "(map? (claim-ctx \"did:ma:runtime#duckie\"))",
        &room_a
    ));

    // 7. The agent accepts the commit-bearing :child and changes parent.
    ma_scheme_actor::state::set_config(make_config("did:ma:runtime", "did:ma:runtime#duckie"));
    agent.define(
        Rc::from("child-msg"),
        sample_msg("did:ma:runtime#room-b", "did:ma:runtime#duckie", child_term),
    );
    eval_all("(on-message child-msg)", &agent).unwrap();
    assert_eq!(eval_str("(node-parent)", &agent), "did:ma:runtime#room-b");
}

// ── Passages: dynamic endpoints and legacy state ─────────────────────────

/// A passage created before the dynamic endpoint list stored its rooms in the
/// scalar `entrance` and `exit` props. Loading the current actor must fold
/// those into `endpoints` and drop the legacy props, or the far end is lost.
#[test]
fn passage_migrates_legacy_entrance_and_exit_endpoints() {
    let env = exit_env();
    ma_scheme_actor::state::set_config(make_config("did:ma:runtime", "did:ma:runtime#passage-x"));
    eval_all(
        r#"
        (set-prop! "entrance" "did:ma:runtime#room-a")
        (set-prop! "exit" "did:ma:other-runtime#room-b")
        "#,
        &env,
    )
    .unwrap();

    eval_all("(on-signal :start)", &env).unwrap();

    assert!(eval_bool(
        r#"(equal? (endpoints) (list "did:ma:runtime#room-a" "did:ma:other-runtime#room-b"))"#,
        &env
    ));
    assert!(!eval_bool(r#"(has-prop? "entrance")"#, &env));
    assert!(!eval_bool(r#"(has-prop? "exit")"#, &env));
}

/// Re-digging from another room registers that room through `:endpoint`. The
/// migrated legacy endpoints must be kept, never replaced by the new arrival.
#[test]
fn passage_endpoint_add_extends_migrated_legacy_endpoints() {
    let env = exit_env();
    ma_scheme_actor::state::set_config(make_config("did:ma:runtime", "did:ma:runtime#passage-x"));
    eval_all(
        r#"
        (set-prop! "endpoints" (list "did:ma:runtime#room-a"))
        (set-prop! "entrance" "did:ma:runtime#room-a")
        (set-prop! "exit" "did:ma:other-runtime#room-b")
        "#,
        &env,
    )
    .unwrap();
    eval_all("(on-signal :start)", &env).unwrap();

    env.define(
        Rc::from("msg"),
        sample_msg(
            "did:ma:third-runtime#concourse",
            "did:ma:runtime#passage-x",
            Value::list(vec![
                Value::symbol(":endpoint"),
                Value::str("did:ma:third-runtime#concourse"),
            ]),
        ),
    );
    eval_all("(on-message msg)", &env).unwrap();

    assert_eq!(
        eval_all("(get-prop \"reply-term:1\")", &env).unwrap(),
        Value::symbol(":ok")
    );
    assert!(eval_bool(
        r#"(equal? (endpoints)
                   (list "did:ma:runtime#room-a"
                         "did:ma:other-runtime#room-b"
                         "did:ma:third-runtime#concourse"))"#,
        &env
    ));
}

/// A scalar `endpoints` value is one endpoint, not an unreadable string: the
/// next registration must extend it rather than discard it.
#[test]
fn passage_scalar_endpoint_string_is_one_endpoint() {
    let env = exit_env();
    ma_scheme_actor::state::set_config(make_config("did:ma:runtime", "did:ma:runtime#passage-x"));
    eval_all(r#"(set-prop! "endpoints" "did:ma:runtime#room-a")"#, &env).unwrap();

    assert!(eval_bool(
        r#"(equal? (endpoints) (list "did:ma:runtime#room-a"))"#,
        &env
    ));

    env.define(
        Rc::from("msg"),
        sample_msg(
            "did:ma:runtime#room-b",
            "did:ma:runtime#passage-x",
            Value::list(vec![
                Value::symbol(":endpoint"),
                Value::str("did:ma:runtime#room-b"),
            ]),
        ),
    );
    eval_all("(on-message msg)", &env).unwrap();

    assert!(eval_bool(
        r#"(equal? (endpoints) (list "did:ma:runtime#room-a" "did:ma:runtime#room-b"))"#,
        &env
    ));
}

/// A rebind in a room on another runtime must tell the passage it now names
/// it; otherwise the passage can never select that room as a destination.
#[test]
fn room_dig_rebind_notifies_the_passage_endpoint() {
    let env = room_env();
    ma_scheme_actor::state::set_config(make_config(
        "did:ma:other-runtime",
        "did:ma:other-runtime#concourse",
    ));
    eval_all(r#"(set-prop! "owner" "did:ma:owner")"#, &env).unwrap();

    env.define(
        Rc::from("msg"),
        rpc_msg("did:ma:owner", "did:ma:other-runtime#concourse", ":dig"),
    );
    eval_all(
        "((find-method :dig) (list \"did:ma:runtime#passage-x\" \"vinduet\") msg)",
        &env,
    )
    .unwrap();

    assert_eq!(
        eval_str("(get-prop \"sent-target:1\")", &env),
        "did:ma:runtime#passage-x"
    );
    assert_eq!(
        eval_all("(get-prop \"sent-term:1\")", &env).unwrap(),
        Value::list(vec![
            Value::symbol(":endpoint"),
            Value::str("did:ma:other-runtime#concourse"),
        ])
    );
}

// ── Faucet virtual-member items ───────────────────────────────────────────

const FAUCET_SELF: &str = "did:ma:runtime#gold-faucet";
const FAUCET_ROOM: &str = "did:ma:runtime#room";
const FAUCET_CONTAINER: &str = "did:ma:runtime#chest";

const ROOM_CHILDREN_CTX: &str = r#"
  (make-map "kind" "room"
    "children"
    (make-map "did:ma:alice"
      (make-map "actor" "did:ma:alice"
                "kind" "agent"
                "protocol" "/ma/agent/0.0.1"
                "name" "Alice"
                "nick" "Alice"
                "description" "Alice")))
"#;

fn faucet_env() -> Rc<ma_scheme_actor::env::Env> {
    ma_scheme_actor::state::load_from_cbor(&empty_state_cbor()).unwrap();
    let env = new_root_env();
    ma_scheme_actor::state::install(&env);
    ma_scheme_actor::msg::install(&env);
    eval_all(include_str!("../stdlib.ma"), &env).unwrap();
    eval_all(include_str!("../actor.ma"), &env).unwrap();
    eval_all(include_str!("../state.ma"), &env).unwrap();
    eval_all(include_str!("../node.ma"), &env).unwrap();
    eval_all(include_str!("../../actors/thing.ma"), &env).unwrap();
    eval_all(include_str!("../../actors/faucet.ma"), &env).unwrap();
    eval_all(
        r#"
        (define (record-send! target term sender)
          (inc-prop! "sent-count" 1)
          (let ((n (number->string (get-prop "sent-count"))))
            (begin
              (set-prop! (string-append "sent-target:" n) target)
              (set-prop! (string-append "sent-term:" n) term)
              (if sender (set-prop! (string-append "sent-sender:" n) sender) #f))))
        (define (record-reply! msg term sender)
          (inc-prop! "reply-count" 1)
          (let ((n (number->string (get-prop "reply-count"))))
            (begin
              (set-prop! (string-append "reply-term:" n) term)
              (if sender (set-prop! (string-append "reply-sender:" n) sender) #f))))
        (define (ma-send! target term) (record-send! target term #f))
        (define (ma-send-as! target term sender) (record-send! target term sender))
        (define (ma-reply! msg term) (record-reply! msg term #f))
        (define (ma-reply-as! msg term sender) (record-reply! msg term sender))
        (define (ma-save-state!) #f)
        (define (ma-random n)
          (inc-prop! "random-counter" 1)
          (get-prop "random-counter"))
        (define (ma-end) (set-prop! "ended" "yes"))
        (define (ma-entity-exists? actor) #t)
        "#,
        &env,
    )
    .unwrap();
    env
}

fn faucet_setup() -> Rc<ma_scheme_actor::env::Env> {
    let env = faucet_env();
    ma_scheme_actor::state::set_config(make_config("did:ma:runtime", FAUCET_SELF));
    eval_all(
        r#"
        (set-prop! "prefix" "gold-")
        (set-prop! "name" "Gold coin")
        (set-prop! "nick" "gold")
        (set-prop! "description" "A shiny gold coin.")
        (set-prop! "owner" "did:ma:alice")
        "#,
        &env,
    )
    .unwrap();
    env
}

fn faucet_send(env: &Rc<ma_scheme_actor::env::Env>, from: &str, to: &str, content: Value) {
    env.define(Rc::from("msg"), sample_msg(from, to, content));
    eval_all("(on-message msg)", env).unwrap();
}

fn faucet_mint(env: &Rc<ma_scheme_actor::env::Env>, requester: &str) -> (String, String) {
    faucet_send(
        env,
        requester,
        FAUCET_SELF,
        Value::list(vec![Value::symbol(":mint")]),
    );
    let replies = eval_int("(get-prop \"reply-count\")", env);
    let sent = eval_int("(get-prop \"sent-count\")", env);
    let item_url = eval_str(
        &format!(r#"(car (cdr (get-prop "reply-term:{replies}")))"#),
        env,
    );
    let frag = eval_str(&format!(r#"(get-prop "sent-sender:{sent}")"#), env);
    (item_url, frag)
}

fn faucet_item_ctx(
    env: &Rc<ma_scheme_actor::env::Env>,
    item_url: &str,
    parent_url: &str,
    parent_ctx: Option<&str>,
) -> Value {
    env.define(Rc::from("item-addr"), Value::str(item_url));
    env.define(Rc::from("parent-addr"), Value::str(parent_url));
    let pctx = parent_ctx.unwrap_or("(make-map)");
    let expr = format!(
        r#"(make-map "actor" item-addr "parent" parent-addr
                     "kind" "thing" "protocol" "/ma/thing/0.0.1"
                     "name" "Gold coin" "nick" "gold"
                     "description" "A shiny gold coin."
                     "parent-ctx" {pctx})"#
    );
    eval_all(&expr, env).unwrap()
}

fn faucet_commit_item(
    env: &Rc<ma_scheme_actor::env::Env>,
    item_url: &str,
    parent_url: &str,
    parent_ctx: Option<&str>,
) {
    let ctx = faucet_item_ctx(env, item_url, parent_url, parent_ctx);
    faucet_send(
        env,
        parent_url,
        item_url,
        Value::list(vec![Value::symbol(":child"), ctx]),
    );
}

fn faucet_item_value(env: &Rc<ma_scheme_actor::env::Env>, frag: &str, expr: &str) -> Value {
    env.define(Rc::from("frag"), Value::str(frag));
    eval_all(expr, env).unwrap()
}

#[test]
fn faucet_mint_creates_virtual_thing_items_sharing_class_values() {
    let env = faucet_setup();
    let (item_url, frag) = faucet_mint(&env, "did:ma:alice");

    assert_eq!(eval_int("(get-prop \"sent-count\")", &env), 1);
    assert_eq!(
        eval_str("(get-prop \"sent-target:1\")", &env),
        "did:ma:alice"
    );
    assert_eq!(eval_str("(get-prop \"sent-sender:1\")", &env), frag);
    assert_eq!(item_url, format!("did:ma:runtime#{frag}"));
    assert!(frag.starts_with("gold-"));
    assert_ne!(frag, "gold-faucet");
    assert_eq!(
        eval_all(r#"(car (get-prop "reply-term:1"))"#, &env).unwrap(),
        Value::symbol(":ok")
    );
    assert_eq!(
        eval_str(
            r#"(ctx-text (cadr (get-prop "sent-term:1")) "actor")"#,
            &env
        ),
        item_url
    );
    assert_eq!(
        eval_str(r#"(ctx-text (cadr (get-prop "sent-term:1")) "kind")"#, &env),
        "thing"
    );
    assert_eq!(
        eval_str(
            r#"(ctx-text (cadr (get-prop "sent-term:1")) "protocol")"#,
            &env
        ),
        "/ma/thing/0.0.1"
    );
    assert_eq!(
        eval_str(
            r#"(ctx-text (cadr (get-prop "sent-term:1")) "parent")"#,
            &env
        ),
        "did:ma:alice"
    );
    assert_eq!(
        eval_str(r#"(ctx-text (cadr (get-prop "sent-term:1")) "name")"#, &env),
        "Gold coin"
    );
    assert_eq!(
        faucet_item_value(&env, &frag, "(item-pending-parent frag)"),
        Value::str("did:ma:alice")
    );
    assert_eq!(
        faucet_item_value(&env, &frag, "(item-parent frag)"),
        Value::str("")
    );

    // Class inspection lists the item's ctx under its full DID-URL.
    faucet_send(&env, "did:ma:alice", FAUCET_SELF, Value::symbol(":items?"));
    env.define(Rc::from("item-addr"), Value::str(&item_url));
    assert_eq!(
        eval_str(
            r#"(ctx-text (map-ref (car (cdr (get-prop "reply-term:2"))) item-addr) "name")"#,
            &env
        ),
        "Gold coin"
    );

    // An item answers as itself and shares the class presentation.
    faucet_send(
        &env,
        "did:ma:alice",
        &item_url,
        Value::list(vec![Value::symbol(":look")]),
    );
    assert_eq!(
        eval_str(r#"(cadr (get-prop "reply-term:3"))"#, &env),
        "Gold coin\nA shiny gold coin."
    );
    assert_eq!(eval_str(r#"(get-prop "reply-sender:3")"#, &env), frag);

    // Item ownership and per-item properties are refused.
    faucet_send(
        &env,
        "did:ma:alice",
        &item_url,
        Value::list(vec![Value::symbol(":owner")]),
    );
    assert_eq!(
        eval_all(r#"(car (get-prop "reply-term:4"))"#, &env).unwrap(),
        Value::symbol(":error")
    );
    assert_eq!(eval_str(r#"(get-prop "reply-sender:4")"#, &env), frag);

    faucet_send(
        &env,
        "did:ma:alice",
        &item_url,
        Value::list(vec![Value::symbol(":name"), Value::str("Silver coin")]),
    );
    assert_eq!(
        eval_all(r#"(car (get-prop "reply-term:5"))"#, &env).unwrap(),
        Value::symbol(":error")
    );
    assert_eq!(
        faucet_item_value(
            &env,
            &frag,
            r#"(ctx-text (item-ctx-for-parent frag "did:ma:alice") "name")"#
        ),
        Value::str("Gold coin")
    );

    // Only the owner may mint once the faucet is claimed.
    faucet_send(
        &env,
        "did:ma:bob",
        FAUCET_SELF,
        Value::list(vec![Value::symbol(":mint")]),
    );
    assert_eq!(
        eval_all(r#"(car (get-prop "reply-term:6"))"#, &env).unwrap(),
        Value::symbol(":error")
    );
    assert_eq!(eval_int("(get-prop \"sent-count\")", &env), 1);
}

#[test]
fn faucet_item_presentation_is_separate_from_host_and_refreshes_parents() {
    let env = faucet_setup();
    eval_all(
        r#"
        (set-prop! "name" "Vannkran")
        (set-prop! "nick" "vannkran")
        (set-prop! "description" "En vannkran.")
        (set-prop! "item-name" "Dråpe")
        (set-prop! "item-nick" "dråpe")
        (set-prop! "item-description" "En dråpe.")
        (set-prop! "owner" "did:ma:runtime#room")
        "#,
        &env,
    )
    .unwrap();

    let (item_url, frag) = faucet_mint(&env, FAUCET_ROOM);
    assert_eq!(eval_str("(name)", &env), "Vannkran");
    assert_eq!(
        eval_str(r#"(ctx-text (cadr (get-prop "sent-term:1")) "name")"#, &env),
        "Dråpe"
    );
    assert_eq!(
        eval_str(r#"(ctx-text (cadr (get-prop "sent-term:1")) "nick")"#, &env),
        "dråpe"
    );
    assert_eq!(
        eval_str(
            r#"(ctx-text (cadr (get-prop "sent-term:1")) "description")"#,
            &env
        ),
        "En dråpe."
    );

    faucet_commit_item(&env, &item_url, FAUCET_ROOM, Some(ROOM_CHILDREN_CTX.trim()));
    faucet_send(
        &env,
        "did:ma:alice",
        &item_url,
        Value::list(vec![Value::symbol(":look")]),
    );
    assert_eq!(
        eval_str(r#"(cadr (get-prop "reply-term:3"))"#, &env),
        "Dråpe\nEn dråpe."
    );

    // Changing an item-* prop on the host refreshes every item at its parent.
    let sent_before = eval_int("(get-prop \"sent-count\")", &env);
    faucet_send(
        &env,
        FAUCET_ROOM,
        FAUCET_SELF,
        Value::list(vec![
            Value::symbol(":prop"),
            Value::str("item-name"),
            Value::str("Ny dråpe"),
        ]),
    );
    let sent_n = (sent_before + 1).to_string();
    assert_eq!(eval_int("(get-prop \"sent-count\")", &env), sent_before + 1);
    assert_eq!(
        eval_str(&format!("(get-prop \"sent-target:{sent_n}\")"), &env),
        FAUCET_ROOM
    );
    assert_eq!(
        eval_str(&format!("(get-prop \"sent-sender:{sent_n}\")"), &env),
        frag
    );
    assert_eq!(
        eval_str(
            &format!(r#"(ctx-text (cadr (get-prop "sent-term:{sent_n}")) "name")"#),
            &env
        ),
        "Ny dråpe"
    );
    assert_eq!(eval_str("(name)", &env), "Vannkran");

    // Shutdown announces a departure ctx for every committed item.
    let sent_before = eval_int("(get-prop \"sent-count\")", &env);
    eval_all("(on-signal :shutdown)", &env).unwrap();
    let sent_n = (sent_before + 1).to_string();
    assert_eq!(eval_int("(get-prop \"sent-count\")", &env), sent_before + 1);
    assert_eq!(
        eval_str(&format!("(get-prop \"sent-target:{sent_n}\")"), &env),
        FAUCET_ROOM
    );
    assert_eq!(
        eval_str(&format!("(get-prop \"sent-sender:{sent_n}\")"), &env),
        frag
    );
    assert_eq!(
        eval_str(
            &format!(r#"(ctx-text (cadr (get-prop "sent-term:{sent_n}")) "parent")"#),
            &env
        ),
        ""
    );
}

#[test]
fn faucet_phone_home_repairs_every_item_handshake() {
    let env = faucet_setup();
    eval_all(r#"(del-prop! "owner")"#, &env).unwrap();
    let (room_item_url, room_frag) = faucet_mint(&env, FAUCET_ROOM);
    faucet_commit_item(&env, &room_item_url, FAUCET_ROOM, None);
    let (held_url, held_frag) = faucet_mint(&env, "did:ma:alice");
    faucet_commit_item(&env, &held_url, "did:ma:alice", None);
    // A mint still waiting for its commit keeps pending-parent = requester.
    let (_pending_url, pending_frag) = faucet_mint(&env, "did:ma:bob");

    // A committed item is re-announced to its recorded parent, and one still
    // waiting for its proposal is re-proposed there instead of silently lost.
    let sent_before = eval_int("(get-prop \"sent-count\")", &env);
    let replies_before = eval_int("(get-prop \"reply-count\")", &env);
    faucet_send(
        &env,
        "did:ma:alice",
        FAUCET_SELF,
        Value::list(vec![Value::symbol(":phone-home")]),
    );
    assert_eq!(
        eval_int("(get-prop \"reply-count\")", &env),
        replies_before + 1
    );
    assert_eq!(
        eval_all(
            &format!(r#"(get-prop "reply-term:{}")"#, replies_before + 1),
            &env
        )
        .unwrap(),
        Value::symbol(":ok")
    );
    assert_eq!(eval_int("(get-prop \"sent-count\")", &env), sent_before + 3);

    let mut pairs = Vec::new();
    for offset in 1..=3 {
        let n = (sent_before + offset).to_string();
        pairs.push((
            eval_str(&format!("(get-prop \"sent-target:{n}\")"), &env),
            eval_str(&format!("(get-prop \"sent-sender:{n}\")"), &env),
            eval_str(
                &format!(r#"(ctx-text (cadr (get-prop "sent-term:{n}")) "parent")"#),
                &env,
            ),
        ));
    }
    assert!(pairs.contains(&(
        FAUCET_ROOM.to_string(),
        room_frag.clone(),
        FAUCET_ROOM.to_string()
    )));
    assert!(pairs.contains(&(
        "did:ma:alice".to_string(),
        held_frag.clone(),
        "did:ma:alice".to_string()
    )));
    assert!(pairs.contains(&(
        "did:ma:bob".to_string(),
        pending_frag.clone(),
        "did:ma:bob".to_string()
    )));
    // Committed items keep their parent; repair never invents a relationship.
    assert_eq!(
        faucet_item_value(&env, &room_frag, "(item-parent frag)"),
        Value::str(FAUCET_ROOM)
    );
    assert_eq!(
        faucet_item_value(&env, &held_frag, "(item-parent frag)"),
        Value::str("did:ma:alice")
    );
    assert_eq!(
        faucet_item_value(&env, &pending_frag, "(item-pending-parent frag)"),
        Value::str("did:ma:bob")
    );
}

#[test]
fn faucet_item_parent_handshake_commits_and_hold_moves_it() {
    let env = faucet_setup();
    eval_all(r#"(set-prop! "owner" "did:ma:runtime#room")"#, &env).unwrap();
    let (item_url, frag) = faucet_mint(&env, FAUCET_ROOM);
    assert_eq!(eval_str("(get-prop \"sent-target:1\")", &env), FAUCET_ROOM);
    faucet_commit_item(&env, &item_url, FAUCET_ROOM, Some(ROOM_CHILDREN_CTX.trim()));
    assert_eq!(
        eval_all(r#"(get-prop "reply-term:2")"#, &env).unwrap(),
        Value::symbol(":ok")
    );
    assert_eq!(eval_str(r#"(get-prop "reply-sender:2")"#, &env), frag);
    assert_eq!(
        faucet_item_value(&env, &frag, "(item-parent frag)"),
        Value::str(FAUCET_ROOM)
    );
    assert_eq!(
        faucet_item_value(&env, &frag, "(item-here frag)"),
        Value::str(FAUCET_ROOM)
    );

    faucet_send(
        &env,
        "did:ma:alice",
        &item_url,
        Value::list(vec![Value::symbol(":where?")]),
    );
    assert_eq!(
        eval_all(r#"(cadr (get-prop "reply-term:3"))"#, &env).unwrap(),
        Value::str(FAUCET_ROOM)
    );

    // Bob is not in the room's cached children, so :hold refuses and refreshes
    // the parent snapshot instead.
    faucet_send(
        &env,
        "did:ma:bob",
        &item_url,
        Value::list(vec![Value::symbol(":hold")]),
    );
    assert_eq!(
        eval_all(r#"(car (get-prop "reply-term:4"))"#, &env).unwrap(),
        Value::symbol(":error")
    );
    assert_eq!(eval_str("(get-prop \"sent-target:2\")", &env), FAUCET_ROOM);
    assert_eq!(eval_str("(get-prop \"sent-sender:2\")", &env), frag);
    assert_eq!(
        faucet_item_value(&env, &frag, "(item-pending-parent frag)"),
        Value::str("")
    );

    // Alice is present, so :hold proposes Alice as the new parent.
    faucet_send(
        &env,
        "did:ma:alice",
        &item_url,
        Value::list(vec![Value::symbol(":hold")]),
    );
    assert_eq!(
        eval_all(r#"(cadr (get-prop "reply-term:5"))"#, &env).unwrap(),
        Value::str("hold requested")
    );
    assert_eq!(
        eval_str("(get-prop \"sent-target:3\")", &env),
        "did:ma:alice"
    );
    assert_eq!(eval_str("(get-prop \"sent-sender:3\")", &env), frag);
    assert_eq!(
        eval_str(
            r#"(ctx-text (cadr (get-prop "sent-term:3")) "parent")"#,
            &env
        ),
        "did:ma:alice"
    );

    faucet_commit_item(&env, &item_url, "did:ma:alice", None);
    assert_eq!(
        eval_all(r#"(get-prop "reply-term:6")"#, &env).unwrap(),
        Value::symbol(":ok")
    );
    assert_eq!(
        faucet_item_value(&env, &frag, "(item-parent frag)"),
        Value::str("did:ma:alice")
    );
    assert_eq!(
        faucet_item_value(&env, &frag, "(item-pending-parent frag)"),
        Value::str("")
    );
    // The room is told the item moved on.
    assert_eq!(eval_str("(get-prop \"sent-target:4\")", &env), FAUCET_ROOM);
    assert_eq!(eval_str("(get-prop \"sent-sender:4\")", &env), frag);
    assert_eq!(
        eval_str(
            r#"(ctx-text (cadr (get-prop "sent-term:4")) "parent")"#,
            &env
        ),
        "did:ma:alice"
    );

    // Roll-call from the committed parent re-announces; a stranger is refused.
    faucet_send(
        &env,
        "did:ma:alice",
        &item_url,
        Value::list(vec![Value::symbol(":roll-call-child")]),
    );
    assert_eq!(
        eval_str("(get-prop \"sent-target:5\")", &env),
        "did:ma:alice"
    );
    faucet_send(
        &env,
        "did:ma:bob",
        &item_url,
        Value::list(vec![Value::symbol(":roll-call-child")]),
    );
    assert_eq!(
        eval_all(r#"(car (get-prop "reply-term:8"))"#, &env).unwrap(),
        Value::symbol(":error")
    );
}

#[test]
fn faucet_item_put_and_take_use_root_relays() {
    let env = faucet_setup();
    eval_all(r#"(set-prop! "owner" "did:ma:runtime#room")"#, &env).unwrap();
    let (item_url, frag) = faucet_mint(&env, FAUCET_ROOM);
    faucet_commit_item(&env, &item_url, FAUCET_ROOM, Some(ROOM_CHILDREN_CTX.trim()));

    // Alice picks the item up.
    faucet_send(
        &env,
        "did:ma:alice",
        &item_url,
        Value::list(vec![Value::symbol(":hold")]),
    );
    let hold_ctx = eval_all(r#"(cadr (get-prop "sent-term:2"))"#, &env).unwrap();
    faucet_send(
        &env,
        "did:ma:alice",
        &item_url,
        Value::list(vec![Value::symbol(":child"), hold_ctx]),
    );

    // Alice initiates a put into the chest.
    faucet_send(
        &env,
        "did:ma:alice",
        &item_url,
        Value::list(vec![Value::symbol(":put"), Value::str(FAUCET_CONTAINER)]),
    );
    assert_eq!(
        eval_all(r#"(car (get-prop "reply-term:5"))"#, &env).unwrap(),
        Value::symbol(":ok")
    );
    assert_eq!(
        eval_str("(get-prop \"sent-target:4\")", &env),
        "did:ma:runtime#root"
    );
    assert_eq!(
        eval_str(r#"(ctx-text (cadr (get-prop "sent-term:4")) "item")"#, &env),
        item_url
    );
    assert_eq!(
        eval_str(
            r#"(ctx-text (cadr (get-prop "sent-term:4")) "container")"#,
            &env
        ),
        FAUCET_CONTAINER
    );

    // Root relays the put request back to the item.
    let put_ctx = eval_all(r#"(cadr (get-prop "sent-term:4"))"#, &env).unwrap();
    faucet_send(
        &env,
        "did:ma:runtime#root",
        &item_url,
        Value::list(vec![Value::symbol(":put"), put_ctx]),
    );
    assert_eq!(
        faucet_item_value(&env, &frag, "(item-pending-parent frag)"),
        Value::str(FAUCET_CONTAINER)
    );
    assert_eq!(
        eval_str("(get-prop \"sent-target:5\")", &env),
        FAUCET_CONTAINER
    );
    assert_eq!(eval_str("(get-prop \"sent-sender:5\")", &env), frag);

    faucet_commit_item(&env, &item_url, FAUCET_CONTAINER, None);
    assert_eq!(
        faucet_item_value(&env, &frag, "(item-parent frag)"),
        Value::str(FAUCET_CONTAINER)
    );
    assert_eq!(
        eval_str("(get-prop \"sent-target:6\")", &env),
        "did:ma:alice"
    );
    assert_eq!(eval_str("(get-prop \"sent-sender:6\")", &env), frag);

    // Root relays the container's take request; the item proposes Alice's hand.
    env.define(Rc::from("item-addr"), Value::str(&item_url));
    env.define(Rc::from("container-addr"), Value::str(FAUCET_CONTAINER));
    let take_ctx = eval_all(
        r#"(make-map "action" "take" "id" "t1" "requestor" "did:ma:alice"
                     "item" item-addr "container" container-addr)"#,
        &env,
    )
    .unwrap();
    faucet_send(
        &env,
        "did:ma:runtime#root",
        &item_url,
        Value::list(vec![Value::symbol(":take"), take_ctx]),
    );
    assert_eq!(
        faucet_item_value(&env, &frag, "(item-pending-parent frag)"),
        Value::str("did:ma:alice")
    );
    assert_eq!(
        eval_str("(get-prop \"sent-target:7\")", &env),
        "did:ma:alice"
    );
    assert_eq!(eval_str("(get-prop \"sent-sender:7\")", &env), frag);
}

#[test]
fn faucet_item_put_is_allowed_for_room_occupant() {
    let env = faucet_setup();
    // The faucet class belongs to the room, not to Alice: she has no per-item
    // ownership, only her presence in the item's parent room.
    eval_all(r#"(set-prop! "owner" "did:ma:runtime#room")"#, &env).unwrap();
    let (item_url, frag) = faucet_mint(&env, FAUCET_ROOM);
    faucet_commit_item(&env, &item_url, FAUCET_ROOM, Some(ROOM_CHILDREN_CTX.trim()));

    faucet_send(
        &env,
        "did:ma:alice",
        &item_url,
        Value::list(vec![Value::symbol(":put"), Value::str(FAUCET_CONTAINER)]),
    );
    assert_eq!(
        eval_all(r#"(car (get-prop "reply-term:3"))"#, &env).unwrap(),
        Value::symbol(":ok")
    );
    assert_eq!(
        eval_str("(get-prop \"sent-target:2\")", &env),
        "did:ma:runtime#root"
    );
    assert_eq!(eval_str("(get-prop \"sent-sender:2\")", &env), frag);
    assert_eq!(
        eval_str(
            r#"(ctx-text (cadr (get-prop "sent-term:2")) "requestor")"#,
            &env
        ),
        "did:ma:alice"
    );

    // Bob is not a child of the item's parent room, so he may not put it.
    faucet_send(
        &env,
        "did:ma:bob",
        &item_url,
        Value::list(vec![Value::symbol(":put"), Value::str(FAUCET_CONTAINER)]),
    );
    assert_eq!(
        eval_all(r#"(car (get-prop "reply-term:4"))"#, &env).unwrap(),
        Value::symbol(":error")
    );
    assert_eq!(eval_int("(get-prop \"sent-count\")", &env), 2);
}

#[test]
fn faucet_item_set_parent_requires_current_parent() {
    let env = faucet_setup();
    let (item_url, frag) = faucet_mint(&env, "did:ma:alice");
    faucet_commit_item(&env, &item_url, "did:ma:alice", None);

    faucet_send(
        &env,
        "did:ma:bob",
        &item_url,
        Value::list(vec![Value::symbol(":set-parent"), Value::str(FAUCET_ROOM)]),
    );
    assert_eq!(
        eval_all(r#"(car (get-prop "reply-term:3"))"#, &env).unwrap(),
        Value::symbol(":error")
    );
    assert_eq!(
        faucet_item_value(&env, &frag, "(item-pending-parent frag)"),
        Value::str("")
    );

    faucet_send(
        &env,
        "did:ma:alice",
        &item_url,
        Value::list(vec![Value::symbol(":set-parent"), Value::str(FAUCET_ROOM)]),
    );
    assert_eq!(
        eval_all(r#"(cadr (get-prop "reply-term:4"))"#, &env).unwrap(),
        Value::str("set-parent requested")
    );
    assert_eq!(
        faucet_item_value(&env, &frag, "(item-pending-parent frag)"),
        Value::str(FAUCET_ROOM)
    );
    assert_eq!(eval_str("(get-prop \"sent-target:2\")", &env), FAUCET_ROOM);
    assert_eq!(eval_str("(get-prop \"sent-sender:2\")", &env), frag);
}

#[test]
fn faucet_item_recycle_is_owner_only_and_class_values_are_shared() {
    let env = faucet_setup();
    let (item_url, frag) = faucet_mint(&env, "did:ma:alice");
    faucet_commit_item(&env, &item_url, "did:ma:alice", None);

    // Rename the class: every item reflects it immediately.
    faucet_send(
        &env,
        "did:ma:alice",
        FAUCET_SELF,
        Value::list(vec![
            Value::symbol(":prop"),
            Value::str("name"),
            Value::str("Gold doubloon"),
        ]),
    );
    assert_eq!(
        eval_all(r#"(get-prop "reply-term:3")"#, &env).unwrap(),
        Value::symbol(":ok")
    );
    faucet_send(
        &env,
        "did:ma:alice",
        &item_url,
        Value::list(vec![Value::symbol(":look")]),
    );
    assert_eq!(
        eval_str(r#"(cadr (get-prop "reply-term:4"))"#, &env),
        "Gold doubloon\nA shiny gold coin."
    );
    assert_eq!(eval_str(r#"(get-prop "reply-sender:4")"#, &env), frag);
    // Renaming the class refreshed the item ctx at its committed parent.
    assert_eq!(
        eval_str("(get-prop \"sent-target:2\")", &env),
        "did:ma:alice"
    );
    assert_eq!(
        eval_str(
            r#"(ctx-text (cadr (get-prop "sent-term:2")) "parent")"#,
            &env
        ),
        "did:ma:alice"
    );
    assert_eq!(
        eval_str(r#"(ctx-text (cadr (get-prop "sent-term:2")) "name")"#, &env),
        "Gold doubloon"
    );

    // A non-owner cannot recycle the item.
    faucet_send(
        &env,
        "did:ma:bob",
        &item_url,
        Value::list(vec![Value::symbol(":recycle")]),
    );
    assert_eq!(
        eval_all(r#"(car (get-prop "reply-term:5"))"#, &env).unwrap(),
        Value::symbol(":error")
    );
    assert_eq!(eval_str(r#"(get-prop "reply-sender:5")"#, &env), frag);
    assert_eq!(
        faucet_item_value(&env, &frag, "(equal? (item-record frag) #f)"),
        Value::Bool(false)
    );

    // The owner's recycle removes the record and sends a departure as the item.
    faucet_send(
        &env,
        "did:ma:alice",
        &item_url,
        Value::list(vec![Value::symbol(":recycle")]),
    );
    assert_eq!(
        eval_all(r#"(get-prop "reply-term:6")"#, &env).unwrap(),
        Value::symbol(":ok")
    );
    assert_eq!(eval_str(r#"(get-prop "reply-sender:6")"#, &env), frag);
    assert_eq!(
        eval_str("(get-prop \"sent-target:3\")", &env),
        "did:ma:alice"
    );
    assert_eq!(eval_str(r#"(get-prop "sent-sender:3")"#, &env), frag);
    assert_eq!(
        eval_str(
            r#"(ctx-text (cadr (get-prop "sent-term:3")) "parent")"#,
            &env
        ),
        ""
    );
    assert_eq!(
        faucet_item_value(&env, &frag, "(equal? (item-record frag) #f)"),
        Value::Bool(true)
    );

    // A recycled address is unknown.
    faucet_send(
        &env,
        "did:ma:alice",
        &item_url,
        Value::list(vec![Value::symbol(":look")]),
    );
    assert_eq!(
        eval_all(r#"(car (get-prop "reply-term:7"))"#, &env).unwrap(),
        Value::symbol(":error")
    );
    assert_eq!(eval_str(r#"(get-prop "reply-sender:7")"#, &env), frag);
}

#[test]
fn faucet_item_parent_ctx_update_helper_tracks_room_here_only() {
    let env = faucet_setup();
    eval_all(
        r#"
        (set-item-record! "gold-helper"
          (make-map "parent" "did:ma:runtime#room"
                    "pending-parent" ""
                    "here" ""
                    "parent-ctx" (make-map)))
        "#,
        &env,
    )
    .unwrap();

    assert_eq!(
        eval_str(
            r#"(map-ref (item-updated-parent-ctx "gold-helper"
                           (item-record "gold-helper")
                           (make-map "parent-ctx" (make-map "kind" "room"))
                           "did:ma:runtime#room")
                       "here")"#,
            &env
        ),
        "did:ma:runtime#room"
    );
    // A non-room parent never rewrites the item's cached `here`.
    assert_eq!(
        eval_str(
            r#"(map-ref (item-updated-parent-ctx "gold-helper"
                           (item-record "gold-helper")
                           (make-map "parent-ctx" (make-map "kind" "thing"))
                           "did:ma:runtime#room")
                       "here")"#,
            &env
        ),
        ""
    );
}
