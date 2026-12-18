//! ma-actor — generic ma-scheme host, `/ma/scheme/actor/0.0.1` (ma-scheme-v1.md).
//!
//! Two Wasm exports, always: `on_message` for incoming messages,
//! `on_signal` for every runtime-originated lifecycle event
//! (`:set-state`/`:set-behaviour`/`:init`/`:start`/`:shutdown`, §3). This
//! collapses what was previously five separately-named lifecycle exports
//! into one — see `lifecycle::on_signal` for the dispatch logic.

pub mod actor;
pub mod builtins;
pub mod cbor;
pub mod env;
pub mod eval;
pub mod include;
pub mod lifecycle;
pub mod msg;
pub mod parser;
pub mod runtime;
pub mod state;
pub mod value;

use std::rc::Rc;

use env::Env;
use eval::eval;
use parser::Parser;
use value::{EvalResult, Value};

/// Build a fresh environment with every core builtin (§8) installed only
/// — no props/msg/config. Used directly by tests exercising just the
/// parser/evaluator; the lifecycle's own `new_full_env` (in
/// `lifecycle.rs`) additionally installs props/config/msg builtins.
pub fn new_root_env() -> Rc<Env> {
    let env = Env::new_root();
    builtins::install(&env);
    #[cfg(test)]
    eval_all(
        r#"
        ; Native tests have no Wasm host. This mock keeps the COSE shape so
        ; traversal code can be exercised without a runtime signer.
        (define mock-signer #f)
        (define (sign value)
          (cbor-encode (make-map "mock-issuer"
                                 (if mock-signer mock-signer
                                     (ma-get-config-key "self"))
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

/// Parse and evaluate every top-level form in `src` against `env`, in
/// order, returning the value of the last one (or `Nil` if `src` is
/// empty). Used by tests; production `:set-behaviour`/`:init` handling
/// goes through `lifecycle`'s own `eval_with_includes` instead (which
/// additionally expands top-level `ma-include-ipfs` forms, §11.1).
pub fn eval_all(src: &str, env: &Rc<Env>) -> EvalResult<Value> {
    let forms = Parser::parse_all(src)?;
    let mut result = Value::Nil;
    for form in &forms {
        result = eval(form, env)?;
    }
    Ok(result)
}

use extism_pdk::*;

#[plugin_fn]
pub fn on_signal(input: Vec<u8>) -> FnResult<()> {
    lifecycle::on_signal(&input)?;
    Ok(())
}

#[plugin_fn]
pub fn on_message(input: Vec<u8>) -> FnResult<Vec<u8>> {
    let msg = lifecycle::decode_cast_input(&input)?;
    // Return value is ignored by the runtime (§3) regardless of whether
    // on-message is defined; outbound communication happens via
    // ma-send!/ma-reply!, not via this return value.
    lifecycle::on_message(msg)?;
    Ok(Vec::new())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ciborium::Value as Cbor;
    use std::rc::Rc;

    fn run(src: &str) -> Value {
        let env = new_root_env();
        eval_all(src, &env).unwrap()
    }

    fn empty_state_cbor() -> Vec<u8> {
        let mut bytes = Vec::new();
        ciborium::ser::into_writer(&Cbor::Map(Vec::new()), &mut bytes).unwrap();
        bytes
    }

    fn room_env() -> Rc<Env> {
        crate::state::load_from_cbor(&empty_state_cbor()).unwrap();
        let env = new_root_env();
        crate::state::install(&env);
        crate::msg::install(&env);
        eval_all(include_str!("../stdlib.ma"), &env).unwrap();
        eval_all(include_str!("../actor.ma"), &env).unwrap();
        eval_all(include_str!("../state.ma"), &env).unwrap();
        eval_all(include_str!("../node.ma"), &env).unwrap();
        eval_all(include_str!("../../actors/room.ma"), &env).unwrap();
        eval_all(
                        r#"
                        (define (ma-send! target term) #f)
                        (define (ma-reply! msg term) #f)
                        (define (ma-save-state!) #f)
                        (define (ma-end) (set-prop! "ended" "yes"))
                        (define (test-actor-claim kind protocol actor nick description)
                            (map-set
                                (map-set
                                    (map-set
                                        (map-set
                                            (map-set
                                                (map-set
                                                    (map-set (make-map) "actor" actor)
                                                    "kind" kind)
                                                "protocol" protocol)
                                            "parent" (canonical-actor (self)))
                                        "name" nick)
                                    "nick" nick)
                                "description" description))
                        (define (test-agent-claim! actor nick)
                            (set-claim! actor (test-actor-claim "agent" "/ma/agent/0.0.1" actor nick "A test agent.")))
                        (define (test-did-presence! did ctx)
                            (remember-child!
                              (map-set
                                (map-set
                                  (map-set ctx "actor" did)
                                  "kind" "h00man")
                                "protocol" "/ma/agent/0.0.1")))
                        "#,
                        &env,
                )
        .unwrap();
        env
    }

    fn agent_env() -> Rc<Env> {
        crate::state::load_from_cbor(&empty_state_cbor()).unwrap();
        let env = new_root_env();
        crate::state::install(&env);
        crate::msg::install(&env);
        eval_all(include_str!("../stdlib.ma"), &env).unwrap();
        eval_all(include_str!("../actor.ma"), &env).unwrap();
        eval_all(include_str!("../state.ma"), &env).unwrap();
        eval_all(include_str!("../node.ma"), &env).unwrap();
        eval_all(include_str!("../../actors/agent.ma"), &env).unwrap();
        eval_all(
            "(define (ma-send! target term) #f) (define (ma-reply! msg term) #f) (define (ma-save-state!) #f) (define (ma-end) (set-prop! \"ended\" \"yes\"))",
            &env,
        )
        .unwrap();
        env
    }

    fn thing_env() -> Rc<Env> {
        crate::state::load_from_cbor(&empty_state_cbor()).unwrap();
        let env = new_root_env();
        crate::state::install(&env);
        crate::msg::install(&env);
        eval_all(include_str!("../stdlib.ma"), &env).unwrap();
        eval_all(include_str!("../actor.ma"), &env).unwrap();
        eval_all(include_str!("../state.ma"), &env).unwrap();
        eval_all(include_str!("../node.ma"), &env).unwrap();
        eval_all(include_str!("../../actors/thing.ma"), &env).unwrap();
        eval_all(
            "(define (ma-send! target term) #f) (define (ma-reply! msg term) #f) (define (ma-save-state!) #f) (define (ma-end) (set-prop! \"ended\" \"yes\"))",
            &env,
        )
        .unwrap();
        env
    }

    fn container_env() -> Rc<Env> {
        crate::state::load_from_cbor(&empty_state_cbor()).unwrap();
        let env = new_root_env();
        crate::state::install(&env);
        crate::msg::install(&env);
        eval_all(include_str!("../stdlib.ma"), &env).unwrap();
        eval_all(include_str!("../actor.ma"), &env).unwrap();
        eval_all(include_str!("../state.ma"), &env).unwrap();
        eval_all(include_str!("../node.ma"), &env).unwrap();
        eval_all(include_str!("../../actors/container.ma"), &env).unwrap();
        eval_all(
            "(define (ma-send! target term) #f) (define (ma-reply! msg term) #f) (define (ma-save-state!) #f) (define (ma-entity-exists? actor) #t) (define (ma-end) (set-prop! \"ended\" \"yes\"))",
            &env,
        )
        .unwrap();
        env
    }

    fn duck_env() -> Rc<Env> {
        let env = agent_env();
        // duck.ma registers its schedules at load, so it needs the runtime
        // config a real plugin load always supplies.
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("started_at".to_string(), "0".to_string());
        crate::state::set_config(config);
        eval_all(include_str!("../../actors/duck.ma"), &env).unwrap();
        env
    }

    fn trigger_env() -> Rc<Env> {
        let env = node_env();
        eval_all(include_str!("../../actors/trigger.ma"), &env).unwrap();
        env
    }

    fn install_send_reply_recorders(env: &Rc<Env>) {
        eval_all(
            r#"
            (define (ma-send! target term)
              (inc-prop! "sent-count" 1)
              (set-prop! (string-append "sent-target:" (number->string (get-prop "sent-count"))) target)
              (set-prop! (string-append "sent-term:" (number->string (get-prop "sent-count"))) term))
            (define (ma-reply! msg term)
              (inc-prop! "reply-count" 1)
              (set-prop! (string-append "reply-term:" (number->string (get-prop "reply-count"))) term))
            "#,
            env,
        )
        .unwrap();
    }

    // An exit is a top-level node, not a room child. A room references it only
    // through its `exits` map (local name -> exit DID-URL); the local name is
    // purely cosmetic. Setting the map directly keeps `ctx:rev` untouched.
    fn remember_exit(env: &Rc<Env>, actor: &str, direction: &str) {
        env.define(Rc::from("exit-actor"), Value::str(actor));
        env.define(Rc::from("exit-direction"), Value::str(direction));
        eval_all(
            "(set-exits! (map-set (exits-map) exit-direction exit-actor))",
            env,
        )
        .unwrap();
    }

    fn root_actor_env() -> Rc<Env> {
        crate::state::load_from_cbor(&empty_state_cbor()).unwrap();
        let env = new_root_env();
        crate::state::install(&env);
        crate::msg::install(&env);
        eval_all(include_str!("../stdlib.ma"), &env).unwrap();
        eval_all(include_str!("../actor.ma"), &env).unwrap();
        eval_all(include_str!("../state.ma"), &env).unwrap();
        eval_all(include_str!("../node.ma"), &env).unwrap();
        eval_all(include_str!("../../actors/root.ma"), &env).unwrap();
        eval_all(
            r#"
            (define (ma-send! target term)
              (set-prop! "sent-target" target)
              (set-prop! "sent-term" term))
            (define (ma-save-state!) #f)
            "#,
            &env,
        )
        .unwrap();
        env
    }

    fn exit_env() -> Rc<Env> {
        crate::state::load_from_cbor(&empty_state_cbor()).unwrap();
        let env = new_root_env();
        crate::state::install(&env);
        crate::msg::install(&env);
        eval_all(include_str!("../stdlib.ma"), &env).unwrap();
        eval_all(include_str!("../actor.ma"), &env).unwrap();
        eval_all(include_str!("../state.ma"), &env).unwrap();
        eval_all(include_str!("../node.ma"), &env).unwrap();
        eval_all(include_str!("../../actors/passage.ma"), &env).unwrap();
        eval_all(
            "(define (ma-send! target term) #f) (define (ma-reply! msg term) #f) (define (ma-save-state!) #f) (define (ma-end) (set-prop! \"ended\" \"yes\")) (define (ma-random n) 42)",
            &env,
        )
        .unwrap();
        env
    }

    fn sample_term_msg(from: &str, to: &str, content: Value) -> Rc<crate::msg::MsgRecord> {
        Rc::new(crate::msg::MsgRecord {
            id: "msg-1".to_string(),
            from: from.to_string(),
            to: to.to_string(),
            created_at: 0,
            exp: 0,
            reply_to: None,
            msg_type: "application/vnd.ma.rpc.request".to_string(),
            content_type: "application/vnd.ma.term".to_string(),
            content,
        })
    }

    fn sample_msg(from: &str, to: &str) -> Rc<crate::msg::MsgRecord> {
        sample_term_msg(from, to, Value::symbol(":test"))
    }

    fn actor_env() -> Rc<Env> {
        crate::state::load_from_cbor(&empty_state_cbor()).unwrap();
        let env = new_root_env();
        crate::state::install(&env);
        crate::msg::install(&env);
        eval_all(include_str!("../stdlib.ma"), &env).unwrap();
        eval_all(include_str!("../actor.ma"), &env).unwrap();
        eval_all(
            "(define (ma-send! target term) #f) (define (ma-reply! msg term) #f) (define (ma-save-state!) #f)",
            &env,
        )
        .unwrap();
        env
    }

    fn runtime_ctx_actor_env() -> Rc<Env> {
        crate::state::load_from_cbor(&empty_state_cbor()).unwrap();
        let env = new_root_env();
        crate::state::install(&env);
        crate::msg::install(&env);
        eval_all(include_str!("../stdlib.ma"), &env).unwrap();
        eval_all(include_str!("../actor.ma"), &env).unwrap();
        eval_all(include_str!("../state.ma"), &env).unwrap();
        eval_all("(define (ma-save-state!) #f)", &env).unwrap();
        env
    }

    fn node_env() -> Rc<Env> {
        crate::state::load_from_cbor(&empty_state_cbor()).unwrap();
        let env = new_root_env();
        crate::state::install(&env);
        crate::msg::install(&env);
        eval_all(include_str!("../stdlib.ma"), &env).unwrap();
        eval_all(include_str!("../actor.ma"), &env).unwrap();
        eval_all(include_str!("../state.ma"), &env).unwrap();
        eval_all(include_str!("../node.ma"), &env).unwrap();
        eval_all(
            "(define (ma-send! target term) #f) (define (ma-reply! msg term) #f) (define (ma-save-state!) #f)",
            &env,
        )
        .unwrap();
        env
    }

    fn eval_str(src: &str, env: &Rc<Env>) -> String {
        match eval_all(src, env).unwrap() {
            Value::Str(s) => s.to_string(),
            other => panic!("expected string, got {other}"),
        }
    }

    fn eval_bool(src: &str, env: &Rc<Env>) -> bool {
        match eval_all(src, env).unwrap() {
            Value::Bool(value) => value,
            other => panic!("expected bool, got {other}"),
        }
    }

    fn eval_int(src: &str, env: &Rc<Env>) -> i64 {
        match eval_all(src, env).unwrap() {
            Value::Int(value) => value,
            other => panic!("expected int, got {other}"),
        }
    }

    #[test]
    fn reverse_reverses_proper_lists() {
        let env = new_root_env();

        assert_eq!(
            eval_all("(reverse (list 1 2 3))", &env).unwrap(),
            Value::list(vec![Value::Int(3), Value::Int(2), Value::Int(1)])
        );
        assert_eq!(eval_all("(reverse '())", &env).unwrap(), Value::Nil);
        assert!(eval_all("(reverse (cons 1 2))", &env).is_err());
        assert!(eval_all("(reverse! (list 1 2 3))", &env).is_err());
    }

    #[test]
    fn actor_metadata_methods_are_generic() {
        let env = actor_env();
        let mut config = std::collections::HashMap::new();
        config.insert("id".to_string(), "lamp".to_string());
        config.insert("kind".to_string(), "/ma/thing/0.0.1".to_string());
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        crate::state::set_config(config);
        install_send_reply_recorders(&env);
        env.define(
            Rc::from("owner_msg"),
            Value::Msg(sample_msg("did:ma:owner", "did:ma:runtime#lamp")),
        );
        env.define(
            Rc::from("other_msg"),
            Value::Msg(sample_msg("did:ma:other", "did:ma:runtime#lamp")),
        );

        eval_all(
            r#"
            (set-prop! "owner" "did:ma:owner")
            ((find-method :name) '() owner_msg)
            ((find-method :description) '() owner_msg)
            ((find-method :kind?) '() owner_msg)
            ((find-method :name) (list "Brass" "Lamp") owner_msg)
            ((find-method :description) (list "A" "warm" "desk" "lamp") owner_msg)
            ((find-method :kind?) (list "/ma/other/0.0.1") owner_msg)
            ((find-method :name) (list "Stolen") other_msg)
            "#,
            &env,
        )
        .unwrap();

        assert_eq!(eval_int("(get-prop \"reply-count\")", &env), 7);
        assert_eq!(
            eval_all("(get-prop \"reply-term:1\")", &env).unwrap(),
            Value::list(vec![Value::symbol(":ok"), Value::str("(none)")])
        );
        assert_eq!(
            eval_all("(get-prop \"reply-term:2\")", &env).unwrap(),
            Value::list(vec![Value::symbol(":ok"), Value::str("(none)")])
        );
        assert_eq!(
            eval_all("(get-prop \"reply-term:3\")", &env).unwrap(),
            Value::list(vec![Value::symbol(":ok"), Value::str("/ma/thing/0.0.1")])
        );
        assert_eq!(
            eval_all("(get-prop \"reply-term:4\")", &env).unwrap(),
            Value::list(vec![Value::symbol(":ok"), Value::str("Brass Lamp")])
        );
        assert_eq!(
            eval_all("(get-prop \"reply-term:5\")", &env).unwrap(),
            Value::list(vec![Value::symbol(":ok"), Value::str("A warm desk lamp")])
        );
        assert_eq!(
            eval_all("(get-prop \"reply-term:6\")", &env).unwrap(),
            Value::list(vec![
                Value::symbol(":error"),
                Value::str("kind is read-only")
            ])
        );
        assert_eq!(
            eval_all("(get-prop \"reply-term:7\")", &env).unwrap(),
            Value::list(vec![
                Value::symbol(":error"),
                Value::str("only owner may set name")
            ])
        );
        assert_eq!(eval_str("(get-prop \"name\")", &env), "Brass Lamp");
        assert_eq!(
            eval_str("(get-prop \"description\")", &env),
            "A warm desk lamp"
        );
    }

    #[test]
    fn actor_name_rejects_did_name() {
        let env = actor_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#lamp".to_string());
        crate::state::set_config(config);
        env.define(
            Rc::from("owner_msg"),
            Value::Msg(sample_msg("did:ma:owner", "did:ma:runtime#lamp")),
        );
        eval_all(
            r#"
            (set-prop! "owner" "did:ma:owner")
            ((find-method :name) (list "did:ma:runtime#fake") owner_msg)
            "#,
            &env,
        )
        .unwrap();

        assert_eq!(
            eval_all("(get-prop \"reply-term:1\")", &env).unwrap(),
            Value::list(vec![
                Value::symbol(":error"),
                Value::str("name must not be a DID or DID-URL")
            ])
        );
        assert!(!eval_bool("(has-prop? \"name\")", &env));
    }

    #[test]
    fn actor_layer_does_not_expose_tree_methods() {
        let env = actor_env();

        assert!(eval_bool("(not (find-method :parent))", &env));
        assert!(eval_bool("(not (find-method :parent?))", &env));
        assert!(eval_bool("(not (find-method :child))", &env));
    }

    #[test]
    fn node_parent_admits_non_room_child_and_confirms_ctx() {
        let env = node_env();
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#dog".to_string());
        config.insert("kind".to_string(), "/ma/agent/0.0.1".to_string());
        crate::state::set_config(config);
        install_send_reply_recorders(&env);
        let collar_ctx = eval_all(
            r#"
                        (map-set
                            (map-set
                                (map-set
                                    (map-set
                                        (map-set
                                            (map-set
                                                (map-set (make-map) "actor" "did:ma:runtime#collar")
                                                "kind" "thing")
                                            "protocol" "/ma/thing/0.0.1")
                                        "parent" "did:ma:runtime#dog")
                                    "name" "collar")
                                "nick" "Halsbånd")
                            "description" "Et rødt halsbånd.")
                        "#,
            &env,
        )
        .unwrap();
        env.define(Rc::from("collar_ctx"), collar_ctx.clone());
        env.define(
            Rc::from("collar_msg"),
            Value::Msg(sample_term_msg(
                "did:ma:runtime#collar",
                "did:ma:runtime#dog",
                Value::list(vec![Value::symbol(":parent"), collar_ctx.clone()]),
            )),
        );

        eval_all("(on-message collar_msg)", &env).unwrap();

        assert!(eval_bool(
            "(map? (child-ctx \"did:ma:runtime#collar\"))",
            &env
        ));
        assert_eq!(
            eval_str("(get-prop \"sent-target:1\")", &env),
            "did:ma:runtime#collar"
        );
        assert_eq!(
            eval_all("(get-prop \"sent-term:1\")", &env).unwrap(),
            eval_all("(list :child (child-ack-ctx collar_ctx))", &env).unwrap()
        );
    }

    #[test]
    fn node_child_commits_parent_and_notifies_only_old_parent() {
        let env = node_env();
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#collar".to_string());
        config.insert("kind".to_string(), "/ma/thing/0.0.1".to_string());
        crate::state::set_config(config);
        install_send_reply_recorders(&env);
        let committed_ctx = eval_all(
            r#"
                        (map-set
                            (map-set
                                (map-set
                                    (map-set
                                        (map-set
                                            (map-set
                                                (map-set (make-map) "actor" "did:ma:runtime#collar")
                                                "kind" "thing")
                                            "protocol" "/ma/thing/0.0.1")
                                        "parent" "did:ma:runtime#dog")
                                    "name" "collar")
                                "nick" "Halsbånd")
                            "description" "Et rødt halsbånd.")
                        "#,
            &env,
        )
        .unwrap();
        env.define(
            Rc::from("parent_msg"),
            Value::Msg(sample_term_msg(
                "did:ma:runtime#dog",
                "did:ma:runtime#collar",
                Value::list(vec![Value::symbol(":child"), committed_ctx]),
            )),
        );

        eval_all(
            r#"
                        (set-prop! "parent" "did:ma:runtime#inventory")
                        (set-prop! "name" "collar")
                        (set-prop! "nick" "Halsbånd")
                        (set-prop! "description" "Et rødt halsbånd.")
                        (set-node-pending-parent! "did:ma:runtime#dog")
                        (on-message parent_msg)
                        "#,
            &env,
        )
        .unwrap();

        assert_eq!(eval_str("(node-parent)", &env), "did:ma:runtime#dog");
        assert_eq!(eval_int("(get-prop \"sent-count\")", &env), 1);
        assert_eq!(
            eval_str("(get-prop \"sent-target:1\")", &env),
            "did:ma:runtime#inventory"
        );

        let first_sent_count = eval_int("(get-prop \"sent-count\")", &env);
        let first_reply_count = eval_int("(get-prop \"reply-count\")", &env);
        let authoritative_ctx = eval_all("(node-ctx)", &env).unwrap();
        env.define(
            Rc::from("authoritative_parent_msg"),
            Value::Msg(sample_term_msg(
                "did:ma:runtime#dog",
                "did:ma:runtime#collar",
                Value::list(vec![Value::symbol(":child"), authoritative_ctx]),
            )),
        );

        eval_all("(on-message authoritative_parent_msg)", &env).unwrap();

        assert_eq!(
            eval_int("(get-prop \"sent-count\")", &env),
            first_sent_count
        );
        assert_eq!(
            eval_int("(get-prop \"reply-count\")", &env),
            first_reply_count + 1
        );

        let refreshed_ctx =
            eval_all("(map-set (node-ctx) \"description\" \"refreshed\")", &env).unwrap();
        env.define(
            Rc::from("refreshed_parent_msg"),
            Value::Msg(sample_term_msg(
                "did:ma:runtime#dog",
                "did:ma:runtime#collar",
                Value::list(vec![Value::symbol(":child"), refreshed_ctx]),
            )),
        );

        eval_all("(on-message refreshed_parent_msg)", &env).unwrap();

        assert_eq!(
            eval_int("(get-prop \"sent-count\")", &env),
            first_sent_count
        );
        assert_eq!(eval_str("(node-description)", &env), "refreshed");
    }

    #[test]
    fn child_refresh_from_a_room_repairs_a_stale_here() {
        let env = agent_env();
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#duckie".to_string());
        config.insert("kind".to_string(), "/ma/scheme/agent/0.0.1".to_string());
        crate::state::set_config(config);
        install_send_reply_recorders(&env);
        let refresh_ctx = eval_all(
            r#"
            (let ((child (map-set
                           (map-set
                             (map-set
                               (map-set (make-map) "actor" "did:ma:runtime#duckie")
                               "kind" "agent")
                             "protocol" "/ma/scheme/agent/0.0.1")
                           "parent" "did:ma:runtime#room")))
              (map-set child "parent-ctx"
                       (make-map "actor" "did:ma:runtime#room"
                                 "kind" "room"
                                 "protocol" "/ma/room/0.0.1")))
            "#,
            &env,
        )
        .unwrap();
        eval_all(
            r#"
            (set-prop! "parent" "did:ma:runtime#room")
            (set-prop! "parent-ctx" (make-map "actor" "did:ma:runtime#room" "kind" "room" "protocol" "/ma/room/0.0.1"))
            (set-prop! "here" "did:ma:guest#concourse")
            "#,
            &env,
        )
        .unwrap();
        env.define(
            Rc::from("refresh_msg"),
            Value::Msg(sample_term_msg(
                "did:ma:runtime#room",
                "did:ma:runtime#duckie",
                Value::list(vec![Value::symbol(":child"), refresh_ctx]),
            )),
        );

        eval_all("(on-message refresh_msg)", &env).unwrap();

        assert_eq!(eval_str("(node-here)", &env), "did:ma:runtime#room");
    }

    #[test]
    fn node_room_parent_is_locked_to_root_and_root_accepts_rooms() {
        let room = node_env();
        let mut room_config = std::collections::HashMap::new();
        room_config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        room_config.insert("self".to_string(), "did:ma:runtime#room".to_string());
        room_config.insert("kind".to_string(), "/ma/room/0.0.1".to_string());
        crate::state::set_config(room_config);

        assert!(eval_bool(
            "(node-parent-admissible? \"did:ma:runtime#root\")",
            &room
        ));
        assert!(eval_bool(
            "(not (node-parent-admissible? \"did:ma:runtime#bag\"))",
            &room
        ));
        assert!(eval_bool(
            "(not (node-parent-admissible? \"did:ma:runtime#room\"))",
            &room
        ));

        let root = node_env();
        let mut root_config = std::collections::HashMap::new();
        root_config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        root_config.insert("self".to_string(), "did:ma:runtime#root".to_string());
        root_config.insert("kind".to_string(), "/ma/root/0.0.1".to_string());
        crate::state::set_config(root_config);
        install_send_reply_recorders(&root);
        let room_ctx = eval_all(
            r#"
                        (map-set
                            (map-set
                                (map-set
                                    (map-set
                                        (map-set
                                            (map-set
                                                (map-set (make-map) "actor" "did:ma:runtime#room")
                                                "kind" "room")
                                            "protocol" "/ma/room/0.0.1")
                                        "parent" "did:ma:runtime#root")
                                    "name" "room")
                                "nick" "Room")
                            "description" "A room.")
                        "#,
            &root,
        )
        .unwrap();
        root.define(Rc::from("room_ctx"), room_ctx);
        root.define(
            Rc::from("room_msg"),
            Value::Msg(sample_term_msg(
                "did:ma:runtime#room",
                "did:ma:runtime#root",
                eval_all("(list :parent room_ctx)", &root).unwrap(),
            )),
        );

        eval_all("(on-message room_msg)", &root).unwrap();

        assert!(eval_bool(
            "(map? (child-ctx \"did:ma:runtime#room\"))",
            &root
        ));
        assert_eq!(
            eval_str("(get-prop \"sent-target:1\")", &root),
            "did:ma:runtime#room"
        );
    }

    fn forge_room_env() -> Rc<Env> {
        let env = room_env();
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#room".to_string());
        crate::state::set_config(config);
        install_send_reply_recorders(&env);
        eval_all(
            r#"
            (define (ma-random n) 42)
            (define (ma-create-actor kind behaviour init fragment)
              (set-prop! "forge-kind" kind)
              (set-prop! "forge-behaviour" (if behaviour behaviour "none"))
              (set-prop! "forge-init" init)
              (set-prop! "forge-fragment" (if fragment fragment "none"))
              "did:ma:runtime#newthing1")
            "#,
            &env,
        )
        .unwrap();
        eval_all(r#"(test-did-presence! "did:ma:owner" (make-map))"#, &env).unwrap();
        env
    }

    fn forge_ctx(env: &Rc<Env>) -> Value {
        eval_all(
            r#"(map-set (map-set (make-map) "kind" "/ma/thing/0.0.1") "name" "Lamp")"#,
            env,
        )
        .unwrap()
    }

    fn send_forge(env: &Rc<Env>, ctx: Value) {
        env.define(
            Rc::from("forge_msg"),
            Value::Msg(sample_term_msg(
                "did:ma:owner",
                "did:ma:runtime#room",
                Value::list(vec![Value::symbol(":forge"), ctx]),
            )),
        );
        eval_all("(on-message forge_msg)", env).unwrap();
    }

    #[test]
    fn room_forge_creates_entity_and_replies_with_url() {
        let env = forge_room_env();
        let ctx = eval_all(
            r#"(map-set (map-set (map-set (make-map) "kind" "/ma/thing/0.0.1") "name" "Lamp") "owner" "did:ma:sneaky")"#,
            &env,
        )
        .unwrap();
        send_forge(&env, ctx);

        assert_eq!(
            eval_str("(get-prop \"forge-kind\")", &env),
            "/ma/thing/0.0.1"
        );
        assert_eq!(eval_str("(get-prop \"forge-behaviour\")", &env), "none");
        // New forge entities carry a kind-prefixed fragment: the short kind
        // derived from the protocol, a dash, then 8 random bytes as hex.
        let fragment = eval_str("(get-prop \"forge-fragment\")", &env);
        assert!(fragment.starts_with("thing-"), "fragment was {fragment}");
        assert_eq!(fragment.len(), 22);
        assert!(fragment[6..].chars().all(|c| c.is_ascii_hexdigit()));
        let init = eval_str("(get-prop \"forge-init\")", &env);
        assert!(init.contains("(set-init-prop! \"name\" \"Lamp\")"));
        assert!(init.contains("(set-init-prop! \"owner\" \"did:ma:owner\")"));
        // The forged entity is born into its forger's hand: parent is the
        // forger, not the room, and genesis announces itself.
        assert!(init.contains("(set-init-prop! \"parent\" \"did:ma:owner\")"));
        assert!(init.contains("(set-init-prop! \"here\" \"did:ma:runtime#room\")"));
        assert!(init.contains("(announce-node-parent!)"));
        assert!(!init.contains("did:ma:sneaky"));
        assert_eq!(
            eval_all("(get-prop \"reply-term:1\")", &env).unwrap(),
            Value::list(vec![
                Value::symbol(":ok"),
                Value::str("did:ma:runtime#newthing1")
            ])
        );
    }

    #[test]
    fn room_forge_seeds_here_from_room() {
        let env = forge_room_env();
        let ctx = forge_ctx(&env);
        send_forge(&env, ctx);

        let init = eval_str("(get-prop \"forge-init\")", &env);
        assert!(init.contains("(set-init-prop! \"here\" \"did:ma:runtime#room\")"));
    }

    #[test]
    fn room_forge_refuses_absent_caller() {
        let env = room_env();
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#room".to_string());
        crate::state::set_config(config);
        install_send_reply_recorders(&env);
        let ctx = forge_ctx(&env);
        send_forge(&env, ctx);

        assert_eq!(
            eval_all("(get-prop \"reply-term:1\")", &env).unwrap(),
            Value::list(vec![
                Value::symbol(":error"),
                Value::str("forge refused: caller is not present in this room")
            ])
        );
    }

    #[test]
    fn room_forge_rejects_ctx_missing_kind_or_name() {
        let env = forge_room_env();
        let ctx = eval_all(r#"(map-set (make-map) "kind" "/ma/thing/0.0.1")"#, &env).unwrap();
        send_forge(&env, ctx);

        assert_eq!(
            eval_all("(get-prop \"reply-term:1\")", &env).unwrap(),
            Value::list(vec![
                Value::symbol(":error"),
                Value::str("usage: :forge <ctx with kind, name>")
            ])
        );
    }

    #[test]
    fn room_forge_rejects_did_name() {
        let env = forge_room_env();
        let ctx = eval_all(
            r#"(map-set (map-set (make-map) "kind" "/ma/thing/0.0.1") "name" "did:ma:runtime#lamp")"#,
            &env,
        )
        .unwrap();
        send_forge(&env, ctx);

        assert_eq!(
            eval_all("(get-prop \"reply-term:1\")", &env).unwrap(),
            Value::list(vec![
                Value::symbol(":error"),
                Value::str("usage: :forge <ctx with kind, name>")
            ])
        );
    }

    #[test]
    fn room_forge_refuses_when_max_children_reached() {
        let env = forge_room_env();
        eval_all(r#"(set-prop! "max-children" "0")"#, &env).unwrap();
        let ctx = forge_ctx(&env);
        send_forge(&env, ctx);

        assert_eq!(
            eval_all("(get-prop \"reply-term:1\")", &env).unwrap(),
            Value::list(vec![
                Value::symbol(":error"),
                Value::str("forge refused: max-children limit reached")
            ])
        );
    }

    #[test]
    fn reply_ok_helpers_split_ack_from_payload() {
        let env = agent_env();
        install_send_reply_recorders(&env);
        env.define(
            Rc::from("msg"),
            Value::Msg(sample_msg("did:ma:caller", "did:ma:actor")),
        );

        eval_all("(reply-ok msg)", &env).unwrap();
        eval_all("(reply-ok-with msg \"payload\")", &env).unwrap();

        assert_eq!(
            eval_all("(get-prop \"reply-term:1\")", &env).unwrap(),
            Value::symbol(":ok")
        );
        assert_eq!(
            eval_all("(get-prop \"reply-term:2\")", &env).unwrap(),
            Value::list(vec![Value::symbol(":ok"), Value::str("payload")])
        );
        assert!(eval_all("(reply-ok msg \"payload\")", &env).is_err());
    }

    #[test]
    fn actor_on_message_does_not_tail_trampoline_msg_record() {
        let env = agent_env();
        env.define(
            Rc::from("msg"),
            Value::Msg(sample_term_msg(
                "did:ma:runtime#concourse",
                "did:ma:runtime#duckie",
                Value::list(vec![
                    Value::symbol(":parent-report"),
                    Value::str("did:ma:runtime#duckie"),
                    Value::str("did:ma:runtime#concourse"),
                    Value::Int(1),
                    Value::str("n1"),
                ]),
            )),
        );

        eval_all("(on-message msg)", &env).unwrap();
    }

    #[test]
    fn duck_on_message_parent_report_uses_current_actor_dispatch() {
        let env = duck_env();
        env.define(
            Rc::from("msg"),
            Value::Msg(sample_term_msg(
                "did:ma:runtime#concourse",
                "did:ma:runtime#duckie",
                Value::list(vec![
                    Value::symbol(":parent-report"),
                    Value::str("did:ma:runtime#duckie"),
                    Value::str("did:ma:runtime#concourse"),
                    Value::Int(1),
                    Value::str("n1"),
                ]),
            )),
        );

        eval_all("(on-message msg)", &env).unwrap();
    }

    #[test]
    fn duck_on_message_parent_report_atom_uses_current_actor_dispatch() {
        let env = duck_env();
        env.define(
            Rc::from("msg"),
            Value::Msg(sample_term_msg(
                "did:ma:runtime#concourse",
                "did:ma:runtime#duckie",
                Value::symbol(":parent-report"),
            )),
        );

        eval_all("(on-message msg)", &env).unwrap();
    }

    #[test]
    fn duck_on_message_parent_query_uses_inherited_actor_handler_args_first() {
        let env = duck_env();
        install_send_reply_recorders(&env);
        env.define(
            Rc::from("msg"),
            Value::Msg(sample_term_msg(
                "did:ma:owner",
                "did:ma:runtime#duckie",
                Value::symbol(":parent?"),
            )),
        );

        eval_all(
            r#"
            (set-prop! "parent" "did:ma:runtime#concourse")
            (on-message msg)
            "#,
            &env,
        )
        .unwrap();

        assert_eq!(eval_int("(get-prop \"reply-count\")", &env), 1);
        assert_eq!(
            eval_all("(get-prop \"reply-term:1\")", &env).unwrap(),
            Value::list(vec![
                Value::symbol(":ok"),
                Value::str("did:ma:runtime#concourse")
            ])
        );
    }

    #[test]
    fn thing_on_message_parent_query_uses_inherited_actor_handler_args_first() {
        let env = thing_env();
        install_send_reply_recorders(&env);
        env.define(
            Rc::from("msg"),
            Value::Msg(sample_term_msg(
                "did:ma:owner",
                "did:ma:runtime#lamp",
                Value::symbol(":parent?"),
            )),
        );

        eval_all(
            r#"
            (set-prop! "parent" "did:ma:runtime#concourse")
            (on-message msg)
            "#,
            &env,
        )
        .unwrap();

        assert_eq!(eval_int("(get-prop \"reply-count\")", &env), 1);
        assert_eq!(
            eval_all("(get-prop \"reply-term:1\")", &env).unwrap(),
            Value::list(vec![
                Value::symbol(":ok"),
                Value::str("did:ma:runtime#concourse")
            ])
        );
    }

    #[test]
    fn duck_quack_speaks_in_room_with_silent_ack() {
        let env = duck_env();
        install_send_reply_recorders(&env);
        env.define(
            Rc::from("msg"),
            Value::Msg(sample_msg("did:ma:owner", "did:ma:runtime#duckie")),
        );

        eval_all(
            r#"
            (set-prop! "parent" "did:ma:runtime#concourse")
            ((find-method :quack) '() msg)
            "#,
            &env,
        )
        .unwrap();

        assert_eq!(eval_int("(get-prop \"sent-count\")", &env), 1);
        assert_eq!(
            eval_str("(get-prop \"sent-target:1\")", &env),
            "did:ma:runtime#concourse"
        );
        assert_eq!(
            eval_all("(get-prop \"sent-term:1\")", &env).unwrap(),
            Value::list(vec![Value::symbol(":say"), Value::str("quack")])
        );
        assert_eq!(eval_int("(get-prop \"reply-count\")", &env), 1);
        assert_eq!(
            eval_all("(get-prop \"reply-term:1\")", &env).unwrap(),
            Value::symbol(":ok")
        );
    }

    #[test]
    fn duck_duck_emotes_in_room_with_silent_ack() {
        let env = duck_env();
        install_send_reply_recorders(&env);
        env.define(
            Rc::from("msg"),
            Value::Msg(sample_msg("did:ma:owner", "did:ma:runtime#duckie")),
        );

        eval_all(
            r#"
            (set-prop! "parent" "did:ma:runtime#concourse")
            ((find-method :duck) '() msg)
            "#,
            &env,
        )
        .unwrap();

        assert_eq!(eval_int("(get-prop \"sent-count\")", &env), 1);
        assert_eq!(
            eval_str("(get-prop \"sent-target:1\")", &env),
            "did:ma:runtime#concourse"
        );
        assert_eq!(
            eval_all("(get-prop \"sent-term:1\")", &env).unwrap(),
            Value::list(vec![
                Value::symbol(":emote"),
                Value::str("waddles through the room. It looks busy.")
            ])
        );
        assert_eq!(eval_int("(get-prop \"reply-count\")", &env), 1);
        assert_eq!(
            eval_all("(get-prop \"reply-term:1\")", &env).unwrap(),
            Value::symbol(":ok")
        );
    }

    #[test]
    fn duck_registers_distinct_schedules() {
        let env = duck_env();
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        crate::state::set_config(config);
        install_send_reply_recorders(&env);

        eval_all(
            r#"
            (duck-schedule-quack!)
            (duck-schedule-duck!)
            (duck-schedule-wander!)
            (duck-schedule-quack!)
            (duck-schedule-duck!)
            (duck-schedule-wander!)
            "#,
            &env,
        )
        .unwrap();

        assert_eq!(eval_int("(get-prop \"sent-count\")", &env), 3);
        assert_eq!(
            eval_all("(get-prop \"sent-term:1\")", &env).unwrap(),
            Value::list(vec![
                Value::str("quack"),
                Value::symbol(":random"),
                Value::Int(600),
                Value::symbol(":quack"),
            ])
        );
        assert_eq!(
            eval_all("(get-prop \"sent-term:2\")", &env).unwrap(),
            Value::list(vec![
                Value::str("duck"),
                Value::symbol(":random"),
                Value::Int(600),
                Value::symbol(":duck"),
            ])
        );
        assert_eq!(
            eval_all("(get-prop \"sent-term:3\")", &env).unwrap(),
            Value::list(vec![
                Value::str("wander"),
                Value::symbol(":random"),
                Value::Int(600),
                Value::symbol(":wander"),
            ])
        );
    }

    #[test]
    fn duck_registers_on_its_host_scheduler_when_here_is_another_runtime() {
        let env = agent_env();
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:host".to_string());
        config.insert("self".to_string(), "did:ma:host#duckie".to_string());
        config.insert("started_at".to_string(), "0".to_string());
        crate::state::set_config(config);

        // The duck is present in another runtime's concourse (a cross-runtime
        // walk), but it is still hosted by did:ma:host. Scheduler traffic must
        // follow the host runtime, not the spatial here-derived runtime.
        eval_all("(set-prop! \"here\" \"did:ma:guest#concourse\")", &env).unwrap();
        assert_eq!(eval_str("(runtime)", &env), "did:ma:guest");

        install_send_reply_recorders(&env);
        eval_all(include_str!("../../actors/duck.ma"), &env).unwrap();

        assert_eq!(
            eval_all("(get-prop \"sent-target:1\")", &env).unwrap(),
            Value::str("did:ma:host#scheduler")
        );
    }

    #[test]
    fn duck_registers_schedules_when_its_source_loads() {
        let env = agent_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("started_at".to_string(), "7".to_string());
        crate::state::set_config(config);

        eval_all(include_str!("../../actors/duck.ma"), &env).unwrap();

        assert_eq!(eval_int("(get-prop \"sent-count\")", &env), 3);
        assert_eq!(
            eval_all("(get-prop \"sent-target:1\")", &env).unwrap(),
            Value::str("did:ma:runtime#scheduler")
        );
        assert_eq!(
            eval_all("(get-prop \"sent-term:3\")", &env).unwrap(),
            Value::list(vec![
                Value::str("wander"),
                Value::symbol(":random"),
                Value::Int(600),
                Value::symbol(":wander"),
            ])
        );
    }

    #[test]
    fn duck_registers_schedules_on_every_start() {
        let env = duck_env();
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("started_at".to_string(), "100".to_string());
        crate::state::set_config(config);
        install_send_reply_recorders(&env);

        eval_all(
            r#"
            (set-prop! "parent" "did:ma:runtime#concourse")
            (on-signal :start)
            "#,
            &env,
        )
        .unwrap();

        // :parent announcement, then phone-home and the three behaviour
        // schedules. The handshake is not confirmed in this test, so the
        // phone-home retry is registered alongside them.
        assert_eq!(eval_int("(get-prop \"sent-count\")", &env), 5);
        assert_eq!(
            eval_all("(get-prop \"sent-term:2\")", &env).unwrap(),
            Value::list(vec![
                Value::str("phone-home"),
                Value::symbol(":in"),
                Value::str("15s"),
                Value::symbol(":phone-home"),
            ])
        );
        assert_eq!(
            eval_all("(get-prop \"sent-term:3\")", &env).unwrap(),
            Value::list(vec![
                Value::str("quack"),
                Value::symbol(":random"),
                Value::Int(600),
                Value::symbol(":quack"),
            ])
        );
        assert_eq!(
            eval_all("(get-prop \"sent-term:4\")", &env).unwrap(),
            Value::list(vec![
                Value::str("duck"),
                Value::symbol(":random"),
                Value::Int(600),
                Value::symbol(":duck"),
            ])
        );
        assert_eq!(
            eval_all("(get-prop \"sent-term:5\")", &env).unwrap(),
            Value::list(vec![
                Value::str("wander"),
                Value::symbol(":random"),
                Value::Int(600),
                Value::symbol(":wander"),
            ])
        );

        // A second :start in the same runtime process must not re-register.
        eval_all("(on-signal :start)", &env).unwrap();
        assert_eq!(eval_int("(get-prop \"sent-count\")", &env), 6);
    }

    #[test]
    fn duck_cmds_include_duck_specific_verbs() {
        let env = duck_env();
        install_send_reply_recorders(&env);
        env.define(
            Rc::from("msg"),
            Value::Msg(sample_msg("did:ma:owner", "did:ma:runtime#duckie")),
        );

        eval_all("((find-method :cmds?) '() msg)", &env).unwrap();

        assert_eq!(eval_int("(get-prop \"reply-count\")", &env), 1);
        assert_eq!(
            eval_all("(get-prop \"reply-term:1\")", &env).unwrap(),
            Value::list(vec![
                Value::symbol(":ok"),
                Value::list(vec![
                    Value::symbol(":wander"),
                    Value::symbol(":claim"),
                    Value::symbol(":take"),
                    Value::symbol(":set-parent"),
                    Value::symbol(":hold"),
                    Value::symbol(":recycle"),
                    Value::symbol(":duck"),
                    Value::symbol(":quack"),
                ])
            ])
        );
    }

    #[test]
    fn duck_agent_registers_its_cmds() {
        let duck = duck_env();
        install_send_reply_recorders(&duck);
        duck.define(
            Rc::from("msg"),
            Value::Msg(sample_msg("did:ma:owner", "did:ma:runtime#duckie")),
        );
        eval_all("((find-method :cmds?) '() msg)", &duck).unwrap();
        assert_eq!(
            eval_all("(get-prop \"reply-term:1\")", &duck).unwrap(),
            Value::list(vec![
                Value::symbol(":ok"),
                Value::list(vec![
                    Value::symbol(":wander"),
                    Value::symbol(":claim"),
                    Value::symbol(":take"),
                    Value::symbol(":set-parent"),
                    Value::symbol(":hold"),
                    Value::symbol(":recycle"),
                    Value::symbol(":duck"),
                    Value::symbol(":quack"),
                ])
            ])
        );
    }

    #[test]
    fn room_direct_did_enter_commits_child_ctx_and_replies() {
        let env = room_env();
        install_send_reply_recorders(&env);
        let did = "did:ma:did";
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:ma".to_string());
        config.insert("self".to_string(), "did:ma:ma#cloud".to_string());
        crate::state::set_config(config);
        eval_all(
            r#"
                        (set-prop! "ctx"
                            (make-map "runtime" "did:ma:ma"
                                                "root" "did:ma:ma#root"
                                                "scheduler" "did:ma:ma#scheduler"
                                                "rev" 1))
                        "#,
            &env,
        )
        .unwrap();

        env.define(
            Rc::from("msg"),
            Value::Msg(sample_msg(did, "did:ma:ma#cloud")),
        );
        env.define(Rc::from("did"), Value::str(did));
        eval_all(
            r#"
            ((find-method :enter)
                            (list "Pondus")
              msg)
            "#,
            &env,
        )
        .unwrap();

        assert_eq!(
            eval_str("(ctx-text (claim-ctx did) \"parent\")", &env),
            "did:ma:ma#cloud"
        );
        assert_eq!(eval_str("(ctx-text (claim-ctx did) \"actor\")", &env), did);
        assert!(eval_bool("(map-has-key? (children-map) did)", &env));
        assert_eq!(eval_str("(speaker-name did)", &env), "Pondus");
        assert_eq!(eval_int("(get-prop \"reply-count\")", &env), 1);
    }

    #[test]
    fn room_who_replies_with_cbor_encodable_occupant_list() {
        let env = room_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#concourse".to_string());
        crate::state::set_config(config);
        eval_all(
            r#"
            (test-did-presence! "did:ma:duckie"
              (make-map "did" "did:ma:duckie"
                        "parent" "did:ma:runtime#concourse"
                        "name" "Duckie"
                        "rev" 5))
            "#,
            &env,
        )
        .unwrap();
        env.define(
            Rc::from("msg"),
            Value::Msg(sample_msg("did:ma:caller", "did:ma:runtime#concourse")),
        );

        eval_all("((find-method :who?) '() msg)", &env).unwrap();

        let reply = eval_all("(get-prop \"reply-term:1\")", &env).unwrap();
        crate::cbor::encode(&reply).unwrap();
        assert!(eval_bool(
            "(pair? (car (cdr (get-prop \"reply-term:1\"))))",
            &env
        ));
        assert_eq!(
            eval_str(
                "(ctx-text (car (car (cdr (get-prop \"reply-term:1\")))) \"name\")",
                &env
            ),
            "Duckie"
        );
    }

    #[test]
    fn room_direct_did_entry_broadcasts_typed_arrival() {
        let env = room_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#room".to_string());
        crate::state::set_config(config);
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
            Value::Msg(sample_msg("did:ma:alice", "did:ma:runtime#room")),
        );

        eval_all("((find-method :enter) (list \"Alice\") msg)", &env).unwrap();

        assert_eq!(eval_str("(get-prop \"sent-target:1\")", &env), "did:ma:bob");
        assert!(eval_bool(
            "(equal? (car (get-prop \"sent-term:1\")) :event)",
            &env
        ));
        assert!(eval_bool(
            "(equal? (car (cdr (get-prop \"sent-term:1\"))) :arrive)",
            &env
        ));
        assert_eq!(
            eval_str(
                "(ctx-text (car (cdr (cdr (get-prop \"sent-term:1\")))) \"did\")",
                &env
            ),
            "did:ma:alice"
        );
    }

    #[test]
    fn room_self_leave_removes_caller_and_rejects_targeted_leave() {
        let env = room_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#room".to_string());
        crate::state::set_config(config);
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

        // Argument-free :leave removes the caller, whatever its address shape.
        env.define(
            Rc::from("msg"),
            Value::Msg(sample_msg("did:ma:alice", "did:ma:runtime#room")),
        );
        eval_all("((find-method :leave) '() msg)", &env).unwrap();
        assert!(!eval_bool(
            "(member-entry? \"did:ma:alice\" (occupants))",
            &env
        ));

        // A targeted :leave <did> from someone else is refused.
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
        env.define(
            Rc::from("msg"),
            Value::Msg(sample_msg("did:ma:bob", "did:ma:runtime#room")),
        );
        eval_all("((find-method :leave) (list \"did:ma:alice\") msg)", &env).unwrap();
        assert!(eval_bool(
            "(member-entry? \"did:ma:alice\" (occupants))",
            &env
        ));
    }

    #[test]
    fn room_self_leave_removes_actor() {
        let env = room_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#room".to_string());
        crate::state::set_config(config);
        eval_all(
            r#"
            (set-claim! "did:ma:runtime#duckie"
              (make-map "actor" "did:ma:runtime#duckie"
                        "kind" "agent"
                        "protocol" "/ma/agent/0.0.1"
                        "parent" "did:ma:runtime#room"
                        "name" "Duckie"
                        "nick" "Duckie"
                        "description" "A duckie."))
            "#,
            &env,
        )
        .unwrap();
        env.define(
            Rc::from("msg"),
            Value::Msg(sample_msg("did:ma:runtime#duckie", "did:ma:runtime#room")),
        );
        eval_all("((find-method :leave) '() msg)", &env).unwrap();

        // A full DID-URL actor can self-leave, not just a bare DID.
        assert!(!eval_bool(
            "(map-has-key? (children-map) \"did:ma:runtime#duckie\")",
            &env
        ));
    }

    #[test]
    fn room_events_broadcast_to_all_children_not_just_bare_dids() {
        let env = room_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#room".to_string());
        crate::state::set_config(config);
        eval_all(
            r#"
            (test-did-presence! "did:ma:alice"
              (make-map "parent" "did:ma:runtime#room"
                        "name" "Alice" "nick" "Alice"
                        "description" "A visitor." "rev" 1))
            (remember-child!
              (make-map "actor" "did:ma:runtime#duckie" "kind" "agent"
                        "protocol" "/ma/agent/0.0.1" "parent" "did:ma:runtime#room"
                        "name" "Duckie" "nick" "Duckie" "description" "A duckie."))
            (remember-child!
              (make-map "actor" "did:ma:runtime#lamp" "kind" "thing"
                        "protocol" "/ma/thing/0.0.1" "parent" "did:ma:runtime#room"
                        "name" "Lamp" "nick" "Lamp" "description" "A lamp."))
            (remember-child!
              (make-map "actor" "did:ma:runtime#kiste" "kind" "container"
                        "protocol" "/ma/container/0.0.1" "parent" "did:ma:runtime#room"
                        "name" "Kiste" "nick" "Kiste" "description" "A chest."))
            "#,
            &env,
        )
        .unwrap();

        env.define(
            Rc::from("msg"),
            Value::Msg(sample_term_msg(
                "did:ma:alice",
                "did:ma:runtime#room",
                Value::list(vec![Value::symbol(":say"), Value::str("hello")]),
            )),
        );
        eval_all("(on-message msg)", &env).unwrap();

        assert_eq!(eval_int("(get-prop \"sent-count\")", &env), 4);
        assert_eq!(
            eval_str("(get-prop \"sent-target:1\")", &env),
            "did:ma:alice"
        );
        assert_eq!(
            eval_str("(get-prop \"sent-target:2\")", &env),
            "did:ma:runtime#duckie"
        );
        assert_eq!(
            eval_str("(get-prop \"sent-target:3\")", &env),
            "did:ma:runtime#kiste"
        );
        assert_eq!(
            eval_str("(get-prop \"sent-target:4\")", &env),
            "did:ma:runtime#lamp"
        );
    }

    #[test]
    fn room_thing_alias_rejects_did_name() {
        let env = room_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#room".to_string());
        crate::state::set_config(config);
        eval_all("(set-prop! \"owner\" \"did:ma:owner\")", &env).unwrap();
        env.define(
            Rc::from("msg"),
            Value::Msg(sample_msg("did:ma:owner", "did:ma:runtime#room")),
        );
        eval_all(
            r#"((find-method :thing) (list "did:ma:runtime#lamp" "did:ma:runtime#lamp") msg)"#,
            &env,
        )
        .unwrap();

        assert_eq!(
            eval_all("(get-prop \"reply-term:1\")", &env).unwrap(),
            Value::list(vec![
                Value::symbol(":error"),
                Value::str("thing alias must not be a DID or DID-URL")
            ])
        );
    }

    #[test]
    fn room_ctx_includes_structured_exits() {
        let env = room_env();
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#room".to_string());
        crate::state::set_config(config);

        assert!(eval_bool(
            "(map-empty? (map-ref (room-ctx) \"children\" (make-map)))",
            &env
        ));

        eval_all(
            r#"
                        (set-exits! (map-set (exits-map) "north" "did:ma:runtime#north-exit"))
                        "#,
            &env,
        )
        .unwrap();

        assert_eq!(
            eval_str(
                "(map-ref (map-ref (room-ctx) \"exits\" (make-map)) \"north\" \"\")",
                &env
            ),
            "did:ma:runtime#north-exit"
        );
    }

    #[test]
    fn room_queries_reply_without_printing() {
        let env = room_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#room".to_string());
        crate::state::set_config(config);
        env.define(
            Rc::from("msg"),
            Value::Msg(sample_msg("did:ma:alice", "did:ma:runtime#room")),
        );
        eval_all(
            r#"
            (test-did-presence! "did:ma:alice"
                          (make-map "actor" "did:ma:alice"
                                    "parent" "did:ma:runtime#room"
                                    "kind" "agent"
                                    "protocol" "/ma/agent/0.0.1"
                                    "name" "Alice"
                                    "nick" "Alice"
                                    "description" "A visitor."))
            "#,
            &env,
        )
        .unwrap();

        eval_all("((find-method :look) '() msg)", &env).unwrap();

        assert_eq!(eval_int("(get-prop \"reply-count\")", &env), 1);
        assert!(eval_bool(
            "(equal? (car (get-prop \"reply-term:1\")) :ok)",
            &env
        ));
        assert!(eval_bool(
            "(map? (car (cdr (get-prop \"reply-term:1\"))))",
            &env
        ));
        assert!(eval_bool(
            "(equal? (ctx-text (map-ref (map-ref (car (cdr (get-prop \"reply-term:1\"))) \"children\" (make-map)) \"did:ma:alice\" (make-map)) \"actor\") \"did:ma:alice\")",
            &env
        ));
        assert!(eval_bool("(not (has-prop? \"sent-count\"))", &env));
    }

    #[test]
    fn room_speech_events_are_typed_and_acknowledged() {
        let env = room_env();
        install_send_reply_recorders(&env);
        eval_all(
            r#"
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
            Value::Msg(sample_msg("did:ma:alice", "did:ma:runtime#room")),
        );

        eval_all("((find-method :say) (list \"hello\") msg)", &env).unwrap();

        assert_eq!(eval_int("(get-prop \"sent-count\")", &env), 1);
        assert!(eval_bool(
            "(equal? (car (get-prop \"sent-term:1\")) :event)",
            &env
        ));
        assert!(eval_bool(
            "(equal? (car (cdr (get-prop \"sent-term:1\"))) :say)",
            &env
        ));
        assert_eq!(
            eval_str(
                "(ctx-text (car (cdr (cdr (get-prop \"sent-term:1\")))) \"did\")",
                &env
            ),
            "did:ma:alice"
        );
        assert_eq!(
            eval_str("(car (cdr (cdr (cdr (get-prop \"sent-term:1\")))))", &env),
            "hello"
        );
        assert_eq!(eval_int("(get-prop \"reply-count\")", &env), 1);
        assert!(eval_bool("(equal? (get-prop \"reply-term:1\") :ok)", &env));
    }

    #[test]
    fn room_announces_actor_child_departure() {
        let env = room_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#room".to_string());
        crate::state::set_config(config);
        eval_all(
            r#"
            (remember-child!
              (make-map "actor" "did:ma:runtime#duckie"
                        "kind" "thing"
                        "protocol" "/ma/thing/0.0.1"
                        "parent" "did:ma:runtime#room"
                        "name" "duckie"
                        "nick" "Duckie"
                        "description" "A duck."))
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
        env.define(
            Rc::from("msg"),
            Value::Msg(sample_msg("did:ma:runtime#duckie", "did:ma:runtime#room")),
        );
        eval_all(
            r#"
            ((find-method :parent)
              (list (make-map "actor" "did:ma:runtime#duckie"
                              "kind" "thing"
                              "protocol" "/ma/thing/0.0.1"
                              "parent" "did:ma:runtime#other"
                              "name" "duckie"
                              "nick" "Duckie"
                              "description" "A duck."))
              msg)
            "#,
            &env,
        )
        .unwrap();

        assert_eq!(eval_int("(get-prop \"sent-count\")", &env), 2);
        assert!(eval_bool(
            "(equal? (car (get-prop \"sent-term:1\")) :event)",
            &env
        ));
        assert!(eval_bool(
            "(equal? (car (cdr (get-prop \"sent-term:1\"))) :leave)",
            &env
        ));
        assert_eq!(
            eval_str(
                "(ctx-text (car (cdr (cdr (get-prop \"sent-term:1\")))) \"actor\")",
                &env
            ),
            "did:ma:runtime#duckie"
        );
        assert!(eval_bool(
            "(equal? (car (get-prop \"sent-term:2\")) :child)",
            &env
        ));
        assert!(eval_bool(
            "(not (map-has-key? (children-map) \"did:ma:runtime#duckie\"))",
            &env
        ));
    }

    #[test]
    fn room_narrates_a_departure_once() {
        let env = room_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#room".to_string());
        crate::state::set_config(config);
        eval_all(
            r#"
            (remember-child!
              (make-map "actor" "did:ma:runtime#duckie"
                        "kind" "thing"
                        "protocol" "/ma/thing/0.0.1"
                        "parent" "did:ma:runtime#room"
                        "name" "duckie"
                        "nick" "Duckie"
                        "description" "A duck."))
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
        env.define(
            Rc::from("msg"),
            Value::Msg(sample_msg("did:ma:runtime#duckie", "did:ma:runtime#room")),
        );
        // The first departure announcement removes the child and narrates the
        // departure; the mover's later commit notification repeats it and must
        // stay silent.
        eval_all(
            r#"
            (define (announce-departure!)
              ((find-method :parent)
               (list (make-map "actor" "did:ma:runtime#duckie"
                               "kind" "thing"
                               "protocol" "/ma/thing/0.0.1"
                               "parent" "did:ma:runtime#other"
                               "name" "duckie"
                               "nick" "Duckie"
                               "description" "A duck."))
               msg))
            (announce-departure!)
            (announce-departure!)
            "#,
            &env,
        )
        .unwrap();

        assert_eq!(eval_int("(get-prop \"sent-count\")", &env), 2);
        assert!(eval_bool(
            "(equal? (car (cdr (get-prop \"sent-term:1\"))) :leave)",
            &env
        ));
        assert!(eval_bool(
            "(equal? (car (get-prop \"sent-term:2\")) :child)",
            &env
        ));
    }

    #[test]
    fn room_announces_visible_actor_arrival() {
        let env = room_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#room".to_string());
        crate::state::set_config(config);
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
        env.define(
            Rc::from("msg"),
            Value::Msg(sample_msg("did:ma:runtime#duckie", "did:ma:runtime#room")),
        );
        eval_all(
            r#"
            ((find-method :parent)
              (list (make-map "actor" "did:ma:runtime#duckie"
                              "kind" "thing"
                              "protocol" "/ma/thing/0.0.1"
                              "parent" "did:ma:runtime#room"
                              "name" "duckie"
                              "nick" "Duckie"
                              "description" "A duck."))
              msg)
            "#,
            &env,
        )
        .unwrap();

        // The arrival goes to Alice, then the room refreshes every child ctx:
        // Alice's direct DID entry and duckie both receive one :child; duckie also gets :here.
        assert_eq!(eval_int("(get-prop \"sent-count\")", &env), 4);
        assert!(eval_bool(
            "(equal? (car (get-prop \"sent-term:1\")) :event)",
            &env
        ));
        assert!(eval_bool(
            "(equal? (car (cdr (get-prop \"sent-term:1\"))) :arrive)",
            &env
        ));
        assert_eq!(
            eval_str(
                "(ctx-text (car (cdr (cdr (get-prop \"sent-term:1\")))) \"actor\")",
                &env
            ),
            "did:ma:runtime#duckie"
        );
        assert!(eval_bool(
            "(equal? (car (get-prop \"sent-term:2\")) :child)",
            &env
        ));
        assert!(eval_bool(
            "(equal? (car (get-prop \"sent-term:3\")) :child)",
            &env
        ));
        assert!(eval_bool(
            "(equal? (car (get-prop \"sent-term:4\")) :here)",
            &env
        ));
    }

    #[test]
    fn room_here_bypasses_parent_gate_for_manual_room_kascade() {
        let env = room_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#room".to_string());
        crate::state::set_config(config);
        eval_all(
            r#"
            (remember-child! (make-map "actor" "did:ma:runtime#lamp"
                                      "kind" "thing"
                                      "protocol" "/ma/thing/0.0.1"
                                      "parent" "did:ma:runtime#room"
                                      "name" "lamp"
                                      "nick" "brass lamp"
                                      "description" "A warm brass lamp."))
            "#,
            &env,
        )
        .unwrap();
        env.define(
            Rc::from("msg"),
            Value::Msg(sample_msg("did:ma:guest", "did:ma:runtime#room")),
        );

        eval_all(
            r#"((find-method :here) (list "did:ma:runtime#room") msg)"#,
            &env,
        )
        .unwrap();

        assert_eq!(
            eval_all("(get-prop \"reply-term:1\")", &env).unwrap(),
            Value::symbol(":ok")
        );
        assert_eq!(eval_str("(get-prop \"here\")", &env), "did:ma:runtime#room");
        assert!(eval_bool(
            "(equal? (car (get-prop \"sent-term:1\")) :here)",
            &env
        ));
    }

    #[test]
    fn room_ctx_contains_protocol_rev_root_parent_and_visible_entries() {
        let env = room_env();
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#room".to_string());
        crate::state::set_config(config);

        let lamp_ctx = eval_all(
            r#"
                        (map-set
                            (map-set
                                (map-set
                                    (map-set
                                        (map-set
                                            (map-set
                                                (map-set (make-map) "actor" "did:ma:runtime#lamp")
                                                "kind" "thing")
                                            "protocol" "/ma/thing/0.0.1")
                                        "parent" "did:ma:runtime#room")
                                    "name" "lamp")
                                "nick" "The Lamp")
                            "description" "A brass lamp.")
                        "#,
            &env,
        )
        .unwrap();
        env.define(Rc::from("lamp_ctx"), lamp_ctx);

        eval_all(
            r#"
                        (set-prop! "ctx:rev" 7)
                        (set-thing! "The Lamp" "did:ma:runtime#lamp")
                        (set-claim! "did:ma:runtime#lamp" lamp_ctx)
                        "#,
            &env,
        )
        .unwrap();
        remember_exit(&env, "did:ma:runtime#north-exit", "north");

        assert_eq!(
            eval_str("(ctx-text (room-ctx) \"protocol\")", &env),
            "/ma/room/0.0.1"
        );
        assert_eq!(
            eval_str("(ctx-text (room-ctx) \"parent\")", &env),
            "did:ma:runtime#root"
        );
        assert_eq!(eval_int("(map-ref (room-ctx) \"rev\" #f)", &env), 7);
        assert!(eval_bool(
            "(not (map-has-key? (room-ctx) \"things\"))",
            &env
        ));
        assert!(eval_bool("(map? (map-ref (room-ctx) \"exits\" #f))", &env));
        assert!(eval_bool(
            r#"(let loop ((ctxs (map-values (map-ref (room-ctx) "children" (make-map)))))
                 (cond ((null? ctxs) #f)
                       ((equal? (ctx-text (car ctxs) "actor") "did:ma:runtime#lamp") #t)
                       (else (loop (cdr ctxs)))))"#,
            &env
        ));
        // The exit lives in the exits map, not among the children.
        assert_eq!(
            eval_str(
                "(map-ref (map-ref (room-ctx) \"exits\" (make-map)) \"north\" \"\")",
                &env
            ),
            "did:ma:runtime#north-exit"
        );
    }

    #[test]
    fn stdlib_canonicalises_actor_refs() {
        let env = new_root_env();
        crate::state::install(&env);
        eval_all(include_str!("../stdlib.ma"), &env).unwrap();
        eval_all(include_str!("../actor.ma"), &env).unwrap();
        eval_all(r#"(define (runtime) "did:ma:runtime")"#, &env).unwrap();

        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        crate::state::set_config(config);

        assert_eq!(
            eval_str(r#"(entity-url "room")"#, &env),
            "did:ma:runtime#room"
        );
        assert_eq!(
            eval_str(r##"(canonical-actor "#room")"##, &env),
            "did:ma:runtime#room"
        );
        assert!(eval_bool(
            r##"(same-actor? "#room" "did:ma:runtime#room")"##,
            &env
        ));
        assert!(!eval_bool(r##"(local-actor-ref? "#room")"##, &env));
        assert!(eval_bool(
            r##"(local-actor-ref? "did:ma:runtime#room")"##,
            &env
        ));
        assert!(!eval_bool(
            r##"(local-actor-ref? "did:ma:other#room")"##,
            &env
        ));
        assert!(eval_bool(r##"(is-did-url? "did:ma:runtime#room")"##, &env));
        assert!(eval_bool(r##"(is-did-url? "did:ma:runtime")"##, &env));
        assert!(eval_bool(r##"(is-did? "did:ma:did")"##, &env));
        assert!(!eval_bool(r##"(is-did? "did:ma:runtime#room")"##, &env));
    }

    #[test]
    fn local_actor_ref_follows_host_runtime_not_spatial_here() {
        let env = new_root_env();
        crate::state::install(&env);
        eval_all(include_str!("../stdlib.ma"), &env).unwrap();
        eval_all(include_str!("../actor.ma"), &env).unwrap();

        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:host".to_string());
        config.insert("self".to_string(), "did:ma:host#box".to_string());
        crate::state::set_config(config);
        eval_all(r#"(set-prop! "here" "did:ma:other#room")"#, &env).unwrap();

        assert!(eval_bool(
            r##"(local-actor-ref? "did:ma:host#thing")"##,
            &env
        ));
        assert!(!eval_bool(
            r##"(local-actor-ref? "did:ma:other#thing")"##,
            &env
        ));
    }

    #[test]
    fn room_owner_transfer_uses_ownership_errors() {
        let env = room_env();
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#room".to_string());
        crate::state::set_config(config);
        install_send_reply_recorders(&env);
        eval_all(
            r#"
            (set-prop! "owner" "did:ma:owner")
            "#,
            &env,
        )
        .unwrap();
        env.define(
            Rc::from("msg"),
            Value::Msg(sample_term_msg(
                "did:ma:other",
                "did:ma:runtime#room",
                Value::symbol(":owner"),
            )),
        );

        eval_all("((find-method :owner) (list \"did:ma:new\") msg)", &env).unwrap();

        assert!(eval_bool("(not (get-prop \"sent-count\"))", &env));
        assert_eq!(
            eval_all("(get-prop \"reply-term:1\")", &env).unwrap(),
            Value::list(vec![
                Value::symbol(":error"),
                Value::str("Only this room's owner can transfer ownership."),
            ])
        );
    }

    #[test]
    fn room_owner_getter_replies_with_raw_did() {
        let env = room_env();
        install_send_reply_recorders(&env);
        eval_all(r#"(set-prop! "owner" "did:ma:owner")"#, &env).unwrap();
        env.define(
            Rc::from("msg"),
            Value::Msg(sample_msg("did:ma:owner", "did:ma:runtime#room")),
        );

        eval_all("((find-method :owner) '() msg)", &env).unwrap();

        assert_eq!(
            eval_all("(get-prop \"reply-term:1\")", &env).unwrap(),
            Value::list(vec![Value::symbol(":ok"), Value::str("did:ma:owner")])
        );
    }

    #[test]
    fn room_leave_occupant_canonicalises_sender() {
        let env = room_env();
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#old-room".to_string());
        crate::state::set_config(config);
        env.define(
            Rc::from("msg"),
            Value::Msg(sample_msg(
                "did:ma:runtime#guest",
                "did:ma:runtime#old-room",
            )),
        );

        eval_all(
            r#"
            (set-label! "did:ma:runtime#guest" "guest")
            (test-agent-claim! "did:ma:runtime#guest" "guest")
            (on-event :leave-occupant '() msg)
            "#,
            &env,
        )
        .unwrap();

        assert_eq!(eval_str("(occupants-text)", &env), "Occupants: none.");
    }

    #[test]
    fn room_children_announcement_registers_dropped_thing() {
        let env = room_env();
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#room".to_string());
        crate::state::set_config(config);
        install_send_reply_recorders(&env);
        eval_all("(define (ma-entity-exists? actor) #t)", &env).unwrap();
        let child_ctx = eval_all(
            r#"
                        (map-set
                            (map-set
                                (map-set
                                    (map-set
                                        (map-set
                                            (map-set
                                                (map-set (make-map) "actor" "did:ma:runtime#lamp")
                                                "kind" "thing")
                                            "protocol" "/ma/thing/0.0.1")
                                        "parent" "did:ma:runtime#room")
                                    "name" "lamp")
                                "nick" "The Lamp")
                            "description" "A brass lamp.")
                        "#,
            &env,
        )
        .unwrap();
        env.define(Rc::from("child_ctx"), child_ctx.clone());
        env.define(
            Rc::from("children_msg"),
            Value::Msg(sample_term_msg(
                "did:ma:runtime#lamp",
                "did:ma:runtime#room",
                Value::list(vec![Value::symbol(":child"), child_ctx]),
            )),
        );

        eval_all("(on-message children_msg)", &env).unwrap();

        assert_eq!(
            eval_str("(thing-ref \"The Lamp\")", &env),
            "did:ma:runtime#lamp"
        );
        assert_eq!(
            eval_str(
                "(ctx-text (claim-ctx \"did:ma:runtime#lamp\") \"parent\")",
                &env
            ),
            "did:ma:runtime#room"
        );
        assert_eq!(
            eval_str("(map-ref (car (things-list)) \"nick\")", &env),
            "The Lamp"
        );
    }

    #[test]
    fn room_children_announcement_registers_dropped_container() {
        let env = room_env();
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#room".to_string());
        crate::state::set_config(config);
        install_send_reply_recorders(&env);
        let container_ctx = eval_all(
                        r#"
                        (map-set
                            (map-set
                                (map-set
                                    (map-set
                                        (map-set
                                            (map-set
                                                (map-set
                                                    (map-set
                                                        (map-set (make-map) "actor" "did:ma:runtime#bag")
                                                        "kind" "container")
                                                    "protocol" "/ma/container/0.0.1")
                                                "parent" "did:ma:runtime#room")
                                            "name" "bag")
                                        "nick" "Vadsekk")
                                    "description" "A sturdy canvas bag.")
                                "rev" 2)
                                "children" (make-map))
                        "#,
                        &env,
                )
                .unwrap();
        env.define(Rc::from("container_ctx"), container_ctx.clone());
        env.define(
            Rc::from("parent_msg"),
            Value::Msg(sample_term_msg(
                "did:ma:runtime#bag",
                "did:ma:runtime#room",
                Value::list(vec![Value::symbol(":parent"), container_ctx]),
            )),
        );

        eval_all("(on-message parent_msg)", &env).unwrap();
        let first_sent_count = eval_int("(get-prop \"sent-count\")", &env);

        eval_all("(on-message parent_msg)", &env).unwrap();

        assert_eq!(
            eval_str("(thing-ref \"Vadsekk\")", &env),
            "did:ma:runtime#bag"
        );
        assert_eq!(
            eval_str("(map-ref (car (things-list)) \"nick\")", &env),
            "Vadsekk"
        );
        assert_eq!(
            eval_int("(get-prop \"sent-count\")", &env),
            first_sent_count + 1
        );
        assert_eq!(
            eval_all(
                &format!("(car (get-prop \"sent-term:{}\"))", first_sent_count + 1),
                &env
            )
            .unwrap(),
            Value::symbol(":child")
        );
    }

    #[test]
    fn room_removes_departed_thing_by_actor_did_url() {
        let env = room_env();
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#room".to_string());
        crate::state::set_config(config);
        install_send_reply_recorders(&env);

        eval_all(
            r#"
            (set-thing! "Aladdins lampe" "did:ma:runtime#lamp")
            (set-claim! "did:ma:runtime#lamp"
                (map-set
                    (map-set
                        (map-set
                            (map-set
                                (map-set
                                    (map-set
                                        (map-set (make-map) "actor" "did:ma:runtime#lamp")
                                        "kind" "thing")
                                    "protocol" "/ma/thing/0.0.1")
                                "parent" "did:ma:runtime#inventory")
                            "name" "lamp")
                        "nick" "Aladdins lampe")
                    "description" "A warm brass lamp."))
            "#,
            &env,
        )
        .unwrap();

        let departed_ctx = eval_all(r#"(claim-ctx "did:ma:runtime#lamp")"#, &env).unwrap();
        env.define(
            Rc::from("departure_msg"),
            Value::Msg(sample_term_msg(
                "did:ma:runtime#lamp",
                "did:ma:runtime#room",
                Value::list(vec![Value::symbol(":parent"), departed_ctx]),
            )),
        );

        eval_all("(on-message departure_msg)", &env).unwrap();

        assert!(eval_bool("(not (thing-ref \"Aladdins lampe\"))", &env));
        assert!(eval_bool("(not (claim-ctx \"did:ma:runtime#lamp\"))", &env));
        assert_eq!(eval_all("(things-list)", &env).unwrap(), Value::Nil);
    }

    #[test]
    fn room_removes_recycled_thing_with_empty_parent_departure_ctx() {
        // Regression test: recycle sends a departure ctx with an explicitly
        // empty "parent" (there is no new parent - the thing is terminating),
        // not a real did-url like the take/drop reparenting flow. The room
        // must still forget the thing.
        let env = room_env();
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#room".to_string());
        crate::state::set_config(config);
        install_send_reply_recorders(&env);

        eval_all(
            r#"
            (set-thing! "Aladdins lampe" "did:ma:runtime#lamp")
            (set-claim! "did:ma:runtime#lamp"
                (map-set
                    (map-set
                        (map-set
                            (map-set
                                (map-set
                                    (map-set
                                        (map-set (make-map) "actor" "did:ma:runtime#lamp")
                                        "kind" "thing")
                                    "protocol" "/ma/thing/0.0.1")
                                "parent" "did:ma:runtime#room")
                            "name" "lamp")
                        "nick" "Aladdins lampe")
                    "description" "A warm brass lamp."))
            "#,
            &env,
        )
        .unwrap();

        let departed_ctx = eval_all(
            r#"(map-set (claim-ctx "did:ma:runtime#lamp") "parent" "")"#,
            &env,
        )
        .unwrap();
        env.define(
            Rc::from("recycle_departure_msg"),
            Value::Msg(sample_term_msg(
                "did:ma:runtime#lamp",
                "did:ma:runtime#room",
                Value::list(vec![Value::symbol(":parent"), departed_ctx]),
            )),
        );

        eval_all("(on-message recycle_departure_msg)", &env).unwrap();

        assert!(eval_bool("(not (thing-ref \"Aladdins lampe\"))", &env));
        assert!(eval_bool("(not (claim-ctx \"did:ma:runtime#lamp\"))", &env));
        assert_eq!(eval_all("(things-list)", &env).unwrap(), Value::Nil);
    }

    #[test]
    fn room_repeated_agent_parent_ctx_is_idempotent() {
        let env = room_env();
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#room".to_string());
        crate::state::set_config(config);
        install_send_reply_recorders(&env);
        eval_all("(define (ma-entity-exists? actor) #t)", &env).unwrap();
        let child_ctx = eval_all(
            r#"
                        (map-set
                            (map-set
                                (map-set
                                    (map-set
                                        (map-set
                                            (map-set
                                                (map-set (make-map) "actor" "did:ma:runtime#duckie")
                                                "kind" "agent")
                                            "protocol" "/ma/scheme/agent/0.0.1")
                                        "parent" "did:ma:runtime#room")
                                    "name" "Rubber Duckie")
                                "nick" "Duckie")
                            "description" "A curious rubber duck.")
                        "#,
            &env,
        )
        .unwrap();
        env.define(
            Rc::from("children_msg"),
            Value::Msg(sample_term_msg(
                "did:ma:runtime#duckie",
                "did:ma:runtime#room",
                Value::list(vec![Value::symbol(":parent"), child_ctx.clone()]),
            )),
        );

        eval_all("(on-message children_msg)", &env).unwrap();
        let first_sent_count = eval_int("(get-prop \"sent-count\")", &env);
        let first_reply_count = eval_int("(get-prop \"reply-count\")", &env);
        let first_rev = eval_int("(get-prop \"ctx:rev\")", &env);

        eval_all("(on-message children_msg)", &env).unwrap();

        assert_eq!(
            eval_int("(get-prop \"sent-count\")", &env),
            first_sent_count + 1
        );
        assert_eq!(
            eval_all(
                &format!("(car (get-prop \"sent-term:{}\"))", first_sent_count + 1),
                &env
            )
            .unwrap(),
            Value::symbol(":child")
        );
        assert_eq!(
            eval_int("(get-prop \"reply-count\")", &env),
            first_reply_count + 1
        );
        assert_eq!(eval_int("(get-prop \"ctx:rev\")", &env), first_rev);
        assert_eq!(eval_str("(occupants-text)", &env), "Occupants: Duckie");
    }

    #[test]
    fn room_thing_parent_ctx_replace_updates_stored_children_key() {
        // The child's own ctx is the authority: a changed :parent announcement
        // replaces the stored children-map key, so look reflects the new
        // name/nick immediately. Re-announcement must not route through the
        // enter ceremony, where a token/label mismatch could reject the
        // update and leave the room serving stale ctx.
        let env = room_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#room".to_string());
        crate::state::set_config(config);
        let lamp_ctx = eval_all(
            r#"
                    (map-set
                        (map-set
                            (map-set
                                (map-set
                                    (map-set
                                        (map-set
                                            (map-set (make-map) "actor" "did:ma:runtime#lamp")
                                            "kind" "thing")
                                        "protocol" "/ma/thing/0.0.1")
                                    "parent" "did:ma:runtime#room")
                                "name" "lamp")
                            "nick" "The Lamp")
                        "description" "A brass lamp.")
                    "#,
            &env,
        )
        .unwrap();
        env.define(
            Rc::from("parent_msg"),
            Value::Msg(sample_term_msg(
                "did:ma:runtime#lamp",
                "did:ma:runtime#room",
                Value::list(vec![Value::symbol(":parent"), lamp_ctx]),
            )),
        );
        eval_all("(on-message parent_msg)", &env).unwrap();

        // The child re-announces with a changed nick, as after :prop nick.
        let renamed_ctx = eval_all(
            r#"
                    (map-set
                        (map-set
                            (map-set
                                (map-set
                                    (map-set
                                        (map-set
                                            (map-set (make-map) "actor" "did:ma:runtime#lamp")
                                            "kind" "thing")
                                        "protocol" "/ma/thing/0.0.1")
                                    "parent" "did:ma:runtime#room")
                                "name" "lamp")
                            "nick" "Lamp v2")
                        "description" "A brass lamp.")
                    "#,
            &env,
        )
        .unwrap();
        env.define(
            Rc::from("renamed_msg"),
            Value::Msg(sample_term_msg(
                "did:ma:runtime#lamp",
                "did:ma:runtime#room",
                Value::list(vec![Value::symbol(":parent"), renamed_ctx]),
            )),
        );
        eval_all("(on-message renamed_msg)", &env).unwrap();

        // The changed announcement also broadcasts an :event :child-ctx event
        // to the room's actors, so clients can refresh exactly this child's key.
        assert!(eval_bool(
            "(let loop ((i 1))
                (if (> i (get-prop \"sent-count\"))
                    #f
                    (let ((term (get-prop (string-append \"sent-term:\" (number->string i)))))
                      (if (and (equal? (car term) :event)
                               (equal? (car (cdr term)) :child-ctx))
                          (equal? (ctx-text (car (cdr (cdr term))) \"nick\") \"Lamp v2\")
                          (loop (+ i 1))))))",
            &env
        ));

        // The stored children-map key now carries the new ctx: look and the
        // derived thing views see "Lamp v2", and the old label is gone.
        assert_eq!(
            eval_str(
                "(ctx-text (claim-ctx \"did:ma:runtime#lamp\") \"nick\")",
                &env
            ),
            "Lamp v2"
        );
        assert_eq!(
            eval_str("(thing-ref \"Lamp v2\")", &env),
            "did:ma:runtime#lamp"
        );
        assert!(eval_bool("(not (thing-ref \"The Lamp\"))", &env));
        assert_eq!(
            eval_str(
                "(ctx-text (map-ref (map-ref (room-ctx) \"children\" (make-map)) \"did:ma:runtime#lamp\" (make-map)) \"nick\")",
                &env
            ),
            "Lamp v2"
        );
    }

    #[test]
    fn room_announces_root_on_init_and_start() {
        let env = room_env();
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#room".to_string());
        config.insert("started_at".to_string(), "123".to_string());
        crate::state::set_config(config);

        eval_all(
            r#"
                        (define (ma-entity-exists? actor) #t)
            (define (ma-send! target term)
              (inc-prop! "sent-count" 1)
              (set-prop! (string-append "sent-target:" (number->string (get-prop "sent-count"))) target)
              (set-prop! (string-append "sent-term:" (number->string (get-prop "sent-count"))) term))
                        (set-prop! "ctx"
                            (make-map "runtime" "did:ma:runtime"
                                                "root" "did:ma:runtime#root"
                                                "scheduler" "did:ma:runtime#scheduler"
                                                "rev" 1))
            (on-signal :init)
            (on-signal :start)
            "#,
            &env,
        )
        .unwrap();

        assert_eq!(eval_int("(get-prop \"sent-count\")", &env), 2);
        assert_eq!(
            eval_str("(get-prop \"sent-target:1\")", &env),
            "did:ma:runtime#root"
        );
        assert!(eval_bool(
            r#"(let ((term (get-prop "sent-term:1")))
                 (and (equal? (car term) :parent)
                      (equal? (ctx-text (car (cdr term)) "actor") "did:ma:runtime#room")
                      (equal? (ctx-text (car (cdr term)) "parent") "did:ma:runtime#root")))"#,
            &env,
        ));
        assert_eq!(
            eval_str("(get-prop \"sent-target:2\")", &env),
            "did:ma:runtime#root"
        );
        assert!(eval_bool(
            r#"(let ((term (get-prop "sent-term:2")))
                 (and (equal? (car term) :parent)
                      (equal? (ctx-text (car (cdr term)) "actor") "did:ma:runtime#room")
                      (equal? (ctx-text (car (cdr term)) "parent") "did:ma:runtime#root")))"#,
            &env,
        ));
    }

    #[test]
    fn node_event_dispatches_to_overridable_hook() {
        let env = thing_env();
        let ctx = eval_all(
            r#"(make-map "actor" "did:ma:alice" "protocol" "/ma/agent/0.0.1")"#,
            &env,
        )
        .unwrap();
        env.define(
            Rc::from("event-msg"),
            Value::Msg(sample_term_msg(
                "did:ma:runtime#room",
                "did:ma:runtime#lamp",
                Value::list(vec![
                    Value::symbol(":event"),
                    Value::symbol(":say"),
                    ctx,
                    Value::str("abrakadabra"),
                ]),
            )),
        );

        // Default node hook is a no-op.
        eval_all("(on-message event-msg)", &env).unwrap();
        assert!(eval_bool("(not (get-prop \"heard\"))", &env));

        eval_all(
            r#"
            (define (node-on-event event args msg)
              (if (equal? event :say)
                  (begin
                    (set-prop! "heard" (arg-at-or-false args 1))
                    (set-prop! "heard-actor" (ctx-text (arg-at-or-false args 0) "actor")))
                  #f))
            "#,
            &env,
        )
        .unwrap();
        eval_all("(on-message event-msg)", &env).unwrap();
        assert_eq!(eval_str("(get-prop \"heard\")", &env), "abrakadabra");
        assert_eq!(eval_str("(get-prop \"heard-actor\")", &env), "did:ma:alice");
    }

    #[test]
    fn movable_and_exit_methods_are_categorised() {
        let thing = thing_env();
        install_send_reply_recorders(&thing);
        thing.define(
            Rc::from("msg"),
            Value::Msg(sample_msg("did:ma:owner", "did:ma:runtime#lamp")),
        );
        eval_all(
            r#"
            ((find-method :cmds?) '() msg)
            ((find-method :rpcs?) '() msg)
            ((find-method :metas?) '() msg)
            "#,
            &thing,
        )
        .unwrap();
        assert_eq!(
            eval_all("(get-prop \"reply-term:1\")", &thing).unwrap(),
            Value::list(vec![
                Value::symbol(":ok"),
                Value::list(vec![
                    Value::symbol(":claim"),
                    Value::symbol(":take"),
                    Value::symbol(":set-parent"),
                    Value::symbol(":hold"),
                    Value::symbol(":recycle"),
                ])
            ])
        );
        assert!(eval_bool(
            "(not (method-member? :parent (car (cdr (get-prop \"reply-term:2\")))))",
            &thing,
        ));
        assert!(eval_bool(
            "(method-member? :parent (car (cdr (get-prop \"reply-term:3\"))))",
            &thing,
        ));

        let exit = exit_env();
        install_send_reply_recorders(&exit);
        exit.define(
            Rc::from("msg"),
            Value::Msg(sample_msg("did:ma:owner", "did:ma:runtime#exit")),
        );
        eval_all("((find-method :cmds?) '() msg)", &exit).unwrap();
        assert_eq!(
            eval_all("(get-prop \"reply-term:1\")", &exit).unwrap(),
            Value::list(vec![
                Value::symbol(":ok"),
                Value::list(vec![Value::symbol(":traverse"), Value::symbol(":fill")]),
            ])
        );
    }

    #[test]
    fn room_methods_are_categorised() {
        let env = room_env();
        install_send_reply_recorders(&env);
        env.define(
            Rc::from("msg"),
            Value::Msg(sample_msg("did:ma:owner", "did:ma:runtime#room")),
        );
        eval_all(
            r#"
            ((find-method :cmds?) '() msg)
            ((find-method :rpcs?) '() msg)
            ((find-method :metas?) '() msg)
            "#,
            &env,
        )
        .unwrap();

        assert!(eval_bool(
            "(method-member? :look (car (cdr (get-prop \"reply-term:1\"))))",
            &env,
        ));
        assert!(eval_bool(
            "(method-member? :say (car (cdr (get-prop \"reply-term:1\"))))",
            &env,
        ));
        assert!(eval_bool(
            "(not (method-member? :take (car (cdr (get-prop \"reply-term:1\")))))",
            &env,
        ));
        assert!(eval_bool(
            "(not (method-member? :drop (car (cdr (get-prop \"reply-term:1\")))))",
            &env,
        ));
        assert!(eval_bool(
            "(method-member? :enter (car (cdr (get-prop \"reply-term:1\"))))",
            &env,
        ));
        assert!(eval_bool(
            "(not (method-member? :move (car (cdr (get-prop \"reply-term:1\")))))",
            &env,
        ));
        assert!(eval_bool(
            "(not (method-member? :nick (car (cdr (get-prop \"reply-term:1\")))))",
            &env,
        ));
        assert!(eval_bool(
            "(method-member? :owner (car (cdr (get-prop \"reply-term:2\"))))",
            &env,
        ));
        assert!(eval_bool(
            "(not (method-member? :name (car (cdr (get-prop \"reply-term:2\")))))",
            &env,
        ));
        assert!(eval_bool(
            "(not (method-member? :description (car (cdr (get-prop \"reply-term:2\")))))",
            &env,
        ));
        assert!(eval_bool(
            "(method-member? :did? (car (cdr (get-prop \"reply-term:2\"))))",
            &env,
        ));
        assert!(eval_bool(
            "(not (method-member? :parent-report (car (cdr (get-prop \"reply-term:2\")))))",
            &env,
        ));
        assert!(eval_bool(
            "(method-member? :child (car (cdr (get-prop \"reply-term:3\"))))",
            &env,
        ));
        assert!(eval_bool(
            "(not (method-member? :parent-report (car (cdr (get-prop \"reply-term:3\")))))",
            &env,
        ));
    }

    #[test]
    fn phone_home_is_open_and_announces_current_parent() {
        let env = agent_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#duckie".to_string());
        crate::state::set_config(config);

        eval_all(
            r#"
            (set-prop! "parent" "did:ma:runtime#room")
            (set-prop! "name" "duckie")
            (set-prop! "nick" "Goldie")
            (set-prop! "description" "A duckie.")
            "#,
            &env,
        )
        .unwrap();

        env.define(
            Rc::from("msg"),
            Value::Msg(sample_msg("did:ma:stranger", "did:ma:runtime#duckie")),
        );

        eval_all("((find-method :phone-home) '() msg)", &env).unwrap();

        assert_eq!(
            eval_str("(get-prop \"sent-target:1\")", &env),
            "did:ma:runtime#room"
        );
        assert_eq!(
            eval_all("(get-prop \"reply-term:1\")", &env).unwrap(),
            Value::symbol(":ok")
        );
    }

    #[test]
    fn room_child_alive_init_notifies_parent() {
        let env = room_env();
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#child".to_string());
        config.insert("parent".to_string(), "parent".to_string());
        config.insert("started_at".to_string(), "123".to_string());
        crate::state::set_config(config);

        eval_all(
            r#"
            (define (ma-send! target term)
              (inc-prop! "sent-count" 1)
              (set-prop! (string-append "sent-target:" (number->string (get-prop "sent-count"))) target)
              (set-prop! (string-append "sent-term:" (number->string (get-prop "sent-count"))) term))
            (set-prop! "schedule:presence:started-at" "123")
            (set-prop! "child-alive-nonce" "nonce-1")
            (set-prop! "child-alive-direction" "dør")
            (notify-child-alive!)
            "#,
            &env,
        )
        .unwrap();

        assert_eq!(eval_int("(get-prop \"sent-count\")", &env), 1);
        assert_eq!(
            eval_str("(get-prop \"sent-target:1\")", &env),
            "did:ma:runtime#parent"
        );
        assert_eq!(
            eval_all("(get-prop \"sent-term:1\")", &env).unwrap(),
            Value::list(vec![
                Value::symbol(":child-alive"),
                Value::str("did:ma:runtime#child"),
                Value::str("/ma/room/0.0.1"),
                Value::str("nonce-1"),
                Value::str("dør"),
            ])
        );
    }

    #[test]
    fn unowned_agent_without_recovery_secret_can_be_claimed() {
        let env = agent_env();
        env.define(
            Rc::from("msg"),
            Value::Msg(sample_msg("did:ma:owner", "did:ma:runtime#duckie")),
        );

        eval_all("((find-method :claim) '() msg)", &env).unwrap();

        assert_eq!(eval_str("(owner)", &env), "did:ma:owner");
    }

    #[test]
    fn unowned_container_without_recovery_secret_can_be_claimed() {
        let env = container_env();
        env.define(
            Rc::from("msg"),
            Value::Msg(sample_msg("did:ma:owner", "did:ma:runtime#bag")),
        );

        eval_all("((find-method :claim) '() msg)", &env).unwrap();

        assert_eq!(eval_str("(owner)", &env), "did:ma:owner");
    }

    #[test]
    fn already_claimed_thing_explains_how_to_reclaim() {
        let env = thing_env();
        install_send_reply_recorders(&env);
        env.define(
            Rc::from("msg"),
            Value::Msg(sample_msg("did:ma:owner", "did:ma:runtime#lamp")),
        );
        eval_all("(set-owner! \"did:ma:owner\")", &env).unwrap();

        eval_all("((find-method :claim) '() msg)", &env).unwrap();

        assert_eq!(
            eval_all("(get-prop \"reply-term:1\")", &env).unwrap(),
            Value::list(vec![
                Value::symbol(":error"),
                Value::str("already claimed. Reclaim with :claim <secret>")
            ])
        );
    }

    #[test]
    fn thing_owner_can_offer_one_time_claim_to_bare_did() {
        let env = thing_env();
        install_send_reply_recorders(&env);
        env.define(
            Rc::from("owner_msg"),
            Value::Msg(sample_msg("did:ma:bob", "did:ma:runtime#duckie")),
        );
        env.define(
            Rc::from("alice_msg"),
            Value::Msg(sample_msg("did:ma:alice", "did:ma:runtime#duckie")),
        );
        env.define(
            Rc::from("eve_msg"),
            Value::Msg(sample_msg("did:ma:eve", "did:ma:runtime#duckie")),
        );
        eval_all(
            r#"
            (set-owner! "did:ma:bob")
            ((find-method :set-recovery-secret) (list "one-time-token") owner_msg)
            ((find-method :claim) (list "one-time-token") alice_msg)
            ((find-method :claim) (list "one-time-token") eve_msg)
            "#,
            &env,
        )
        .unwrap();

        assert_eq!(eval_str("(owner)", &env), "did:ma:alice");
        assert!(eval_bool("(not (recovery-secret))", &env));
        assert_eq!(
            eval_all("(get-prop \"reply-term:2\")", &env).unwrap(),
            Value::list(vec![Value::symbol(":ok"), Value::str("claimed")])
        );
        assert_eq!(
            eval_all("(get-prop \"reply-term:3\")", &env).unwrap(),
            Value::list(vec![Value::symbol(":error"), Value::str("claim failed")])
        );
    }

    #[test]
    fn thing_claim_offer_rejects_non_owner_setup_and_extra_arguments() {
        let env = thing_env();
        install_send_reply_recorders(&env);
        env.define(
            Rc::from("owner_msg"),
            Value::Msg(sample_msg("did:ma:bob", "did:ma:runtime#duckie")),
        );
        env.define(
            Rc::from("alice_msg"),
            Value::Msg(sample_msg("did:ma:alice", "did:ma:runtime#duckie")),
        );
        eval_all(
            r#"
            (set-owner! "did:ma:bob")
            ((find-method :set-recovery-secret) (list "stolen-token") alice_msg)
            ((find-method :set-recovery-secret) (list "real-token") owner_msg)
            ((find-method :claim) (list "real-token" "extra") alice_msg)
            "#,
            &env,
        )
        .unwrap();

        assert_eq!(eval_str("(owner)", &env), "did:ma:bob");
        assert_eq!(eval_str("(recovery-secret)", &env), "real-token");
        assert_eq!(
            eval_all("(get-prop \"reply-term:1\")", &env).unwrap(),
            Value::list(vec![
                Value::symbol(":error"),
                Value::str("only owner may set recovery secret")
            ])
        );
        assert_eq!(
            eval_all("(get-prop \"reply-term:3\")", &env).unwrap(),
            Value::list(vec![
                Value::symbol(":error"),
                Value::str("usage: :claim [secret]")
            ])
        );
    }

    /// Put an agent in a room whose cached room ctx advertises `exits`, as a
    /// room's :child ack supplies it. Also pins ma-random so traverseIds are
    /// predictable.
    fn agent_in_room(env: &Rc<Env>, exits: &str) {
        eval_all(
            &format!(
                "(define (ma-random n) 42)\n\
                 (set-prop! \"parent\" \"did:ma:runtime#concourse\")\n\
                 (set-prop! \"parent-ctx\" (make-map \"kind\" \"room\" \"exits\" {exits}))"
            ),
            env,
        )
        .unwrap();
    }

    #[test]
    fn agent_enter_sends_a_direct_room_entry_ctx() {
        let env = agent_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#duckie".to_string());
        crate::state::set_config(config);

        // The bootstrap init payload uses this helper to join the start room.
        eval_all("(enter \"did:ma:runtime#garden\")", &env).unwrap();

        assert_eq!(eval_int("(get-prop \"sent-count\")", &env), 1);
        assert_eq!(
            eval_str("(get-prop \"sent-target:1\")", &env),
            "did:ma:runtime#garden"
        );
        assert!(eval_bool(
            "(equal? (car (get-prop \"sent-term:1\")) :enter)",
            &env
        ));
        assert!(eval_bool(
            "(equal? (ctx-text (car (cdr (get-prop \"sent-term:1\"))) \"actor\") \"did:ma:runtime#duckie\")",
            &env
        ));
        assert!(eval_bool(
            "(equal? (ctx-text (car (cdr (get-prop \"sent-term:1\"))) \"kind\") \"agent\")",
            &env
        ));
        assert!(eval_bool(
            "(equal? (ctx-text (car (cdr (get-prop \"sent-term:1\"))) \"parent\") \"did:ma:runtime#garden\")",
            &env
        ));
    }

    #[test]
    fn agent_help_lists_shared_movement_verbs_once() {
        let env = agent_env();
        install_send_reply_recorders(&env);
        env.define(
            Rc::from("msg"),
            Value::Msg(sample_msg("did:ma:owner", "did:ma:runtime#duckie")),
        );

        eval_all("((find-method :help) '() msg)", &env).unwrap();

        let help = eval_str("(car (cdr (get-prop \"reply-term:1\")))", &env);
        assert_eq!(help.matches(":wander").count(), 1, "help was {help}");
        assert_eq!(help.matches(":exits?").count(), 1, "help was {help}");
        assert!(help.contains(":about"), "help was {help}");
    }

    #[test]
    fn duck_help_appends_specific_verbs_to_the_shared_list() {
        let env = duck_env();
        install_send_reply_recorders(&env);
        env.define(
            Rc::from("msg"),
            Value::Msg(sample_msg("did:ma:owner", "did:ma:runtime#duckie")),
        );

        eval_all("((find-method :help) '() msg)", &env).unwrap();

        let help = eval_str("(car (cdr (get-prop \"reply-term:1\")))", &env);
        assert_eq!(help.matches(":wander").count(), 1, "help was {help}");
        assert_eq!(help.matches(":quack").count(), 1, "help was {help}");
        assert!(help.contains(":duck"), "help was {help}");
    }

    #[test]
    fn agent_wander_sends_a_signed_leave_intent_to_its_room() {
        let env = agent_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#duckie".to_string());
        crate::state::set_config(config);
        env.define(
            Rc::from("msg"),
            Value::Msg(sample_msg("did:ma:owner", "did:ma:runtime#duckie")),
        );
        agent_in_room(
            &env,
            "(map-set (make-map) \"north\" \"did:ma:runtime#north-exit\")",
        );

        eval_all("((find-method :wander) '() msg)", &env).unwrap();

        assert_eq!(eval_int("(get-prop \"sent-count\")", &env), 1);
        assert_eq!(
            eval_str("(get-prop \"sent-target:1\")", &env),
            "did:ma:runtime#concourse"
        );
        assert!(eval_bool(
            "(equal? (car (get-prop \"sent-term:1\")) :leave)",
            &env
        ));
        assert!(eval_bool(
            "(let ((s (signed-statement (car (cdr (get-prop \"sent-term:1\"))))))
               (and (map? s)
                    (equal? (ctx-text (statement-payload s) \"did\") \"did:ma:runtime#duckie\")
                    (equal? (ctx-text (statement-payload s) \"source\") \"did:ma:runtime#concourse\")
                    (equal? (ctx-text (statement-payload s) \"passage\") \"did:ma:runtime#north-exit\")
                    (equal? (ctx-text (statement-payload s) \"traverseId\") \"42-42\")))",
            &env
        ));
        assert_eq!(eval_int("(get-prop \"reply-count\")", &env), 1);
        assert_eq!(
            eval_all("(get-prop \"reply-term:1\")", &env).unwrap(),
            Value::symbol(":ok")
        );
    }

    #[test]
    fn agent_wander_forwards_a_named_direction() {
        let env = agent_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#duckie".to_string());
        crate::state::set_config(config);
        env.define(
            Rc::from("msg"),
            Value::Msg(sample_msg("did:ma:owner", "did:ma:runtime#duckie")),
        );
        agent_in_room(
            &env,
            "(map-set (make-map) \"north\" \"did:ma:runtime#north-exit\")",
        );

        eval_all("((find-method :wander) (list \"north\") msg)", &env).unwrap();

        assert!(eval_bool(
            "(let ((s (signed-statement (car (cdr (get-prop \"sent-term:1\"))))))
               (equal? (ctx-text (statement-payload s) \"passage\") \"did:ma:runtime#north-exit\"))",
            &env
        ));
    }

    #[test]
    fn agent_wander_rejects_an_unknown_direction() {
        let env = agent_env();
        install_send_reply_recorders(&env);
        env.define(
            Rc::from("msg"),
            Value::Msg(sample_msg("did:ma:owner", "did:ma:runtime#duckie")),
        );
        agent_in_room(
            &env,
            "(map-set (make-map) \"north\" \"did:ma:runtime#north-exit\")",
        );

        eval_all("((find-method :wander) (list \"south\") msg)", &env).unwrap();

        assert!(eval_bool("(not (has-prop? \"sent-count\"))", &env));
        assert_eq!(
            eval_all("(get-prop \"reply-term:1\")", &env).unwrap(),
            Value::list(vec![
                Value::symbol(":error"),
                Value::str("no exit named south here")
            ])
        );
    }

    #[test]
    fn agent_exits_lists_the_cached_room_exits() {
        let env = agent_env();
        install_send_reply_recorders(&env);
        env.define(
            Rc::from("msg"),
            Value::Msg(sample_msg("did:ma:owner", "did:ma:runtime#duckie")),
        );
        agent_in_room(
            &env,
            "(map-set (make-map) \"north\" \"did:ma:runtime#north-exit\")",
        );

        eval_all("((find-method :exits?) '() msg)", &env).unwrap();

        assert!(eval_bool("(not (has-prop? \"sent-count\"))", &env));
        assert!(eval_bool(
            "(equal? (ctx-text (car (car (cdr (get-prop \"reply-term:1\")))) \"name\") \"north\")",
            &env
        ));
        assert!(eval_bool(
            "(equal? (ctx-text (car (car (cdr (get-prop \"reply-term:1\")))) \"actor\") \"did:ma:runtime#north-exit\")",
            &env
        ));
    }

    #[test]
    fn agent_refuses_a_second_wander_while_one_is_in_flight() {
        let env = agent_env();
        install_send_reply_recorders(&env);
        env.define(
            Rc::from("msg"),
            Value::Msg(sample_msg("did:ma:owner", "did:ma:runtime#duckie")),
        );
        agent_in_room(
            &env,
            "(map-set (make-map) \"north\" \"did:ma:runtime#north-exit\")",
        );

        eval_all(
            r#"
            ((find-method :wander) '() msg)
            ((find-method :wander) '() msg)
            "#,
            &env,
        )
        .unwrap();

        assert_eq!(eval_int("(get-prop \"sent-count\")", &env), 1);
        assert_eq!(
            eval_all("(get-prop \"reply-term:2\")", &env).unwrap(),
            Value::list(vec![
                Value::symbol(":error"),
                Value::str("movement already pending")
            ])
        );
    }

    #[test]
    fn agent_wander_refuses_a_fixed_agent() {
        let env = agent_env();
        install_send_reply_recorders(&env);
        env.define(
            Rc::from("msg"),
            Value::Msg(sample_msg("did:ma:owner", "did:ma:runtime#duckie")),
        );
        agent_in_room(
            &env,
            "(map-set (make-map) \"north\" \"did:ma:runtime#north-exit\")",
        );

        eval_all(
            r#"
            (set-prop! "fixed" #t)
            ((find-method :wander) '() msg)
            "#,
            &env,
        )
        .unwrap();

        assert!(eval_bool("(not (has-prop? \"sent-count\"))", &env));
        assert_eq!(
            eval_all("(get-prop \"reply-term:1\")", &env).unwrap(),
            Value::list(vec![
                Value::symbol(":error"),
                Value::str("fixed node cannot be moved")
            ])
        );
    }

    #[test]
    fn agent_wander_accepts_its_own_scheduled_dispatch() {
        let env = agent_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        crate::state::set_config(config);
        env.define(
            Rc::from("msg"),
            Value::Msg(sample_msg(
                "did:ma:runtime#scheduler",
                "did:ma:runtime#duckie",
            )),
        );
        agent_in_room(
            &env,
            "(map-set (make-map) \"north\" \"did:ma:runtime#north-exit\")",
        );

        eval_all(
            r#"
            (set-prop! "owner" "did:ma:owner")
            ((find-method :wander) '() msg)
            "#,
            &env,
        )
        .unwrap();

        assert_eq!(eval_int("(get-prop \"sent-count\")", &env), 1);
        assert_eq!(
            eval_all("(get-prop \"reply-term:1\")", &env).unwrap(),
            Value::symbol(":ok")
        );
    }

    #[test]
    fn thing_prop_update_announces_updated_ctx_to_parent() {
        let env = thing_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#lamp".to_string());
        crate::state::set_config(config);

        eval_all(
            r#"
            (set-prop! "parent" "did:ma:runtime#inventory")
            (set-prop! "owner" "did:ma:owner")
            (set-prop! "name" "lamp")
            (set-prop! "nick" "lamp")
            (set-prop! "description" "A brass lamp.")
            "#,
            &env,
        )
        .unwrap();
        env.define(
            Rc::from("prop_msg"),
            Value::Msg(sample_term_msg(
                "did:ma:owner",
                "did:ma:runtime#lamp",
                Value::list(vec![
                    Value::symbol(":prop"),
                    Value::str("nick"),
                    Value::str("shiny lamp"),
                ]),
            )),
        );
        // The parent handshake is already confirmed, so only the prop change
        // itself re-announces.
        eval_all("(set! parent-confirmed? #t)", &env).unwrap();
        eval_all("(on-message prop_msg)", &env).unwrap();

        assert_eq!(eval_str("(nick)", &env), "shiny lamp");
        assert_eq!(
            eval_str("(get-prop \"sent-target:1\")", &env),
            "did:ma:runtime#inventory"
        );
        assert_eq!(
            eval_all("(car (get-prop \"sent-term:1\"))", &env).unwrap(),
            Value::symbol(":parent"),
        );
        assert_eq!(
            eval_str(
                "(ctx-text (car (cdr (get-prop \"sent-term:1\"))) \"nick\")",
                &env
            ),
            "shiny lamp"
        );
        assert_eq!(
            eval_all("(get-prop \"reply-term:1\")", &env).unwrap(),
            Value::symbol(":ok"),
        );
    }

    #[test]
    fn thing_visible_prop_update_announces_updated_ctx_to_parent() {
        let env = thing_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#lamp".to_string());
        crate::state::set_config(config);

        eval_all(
            r#"
            (set-prop! "parent" "did:ma:runtime#room")
            (set-prop! "owner" "did:ma:owner")
            (set-prop! "name" "lamp")
            (set-prop! "nick" "lamp")
            (set-prop! "description" "A brass lamp.")
            "#,
            &env,
        )
        .unwrap();
        env.define(
            Rc::from("prop_msg"),
            Value::Msg(sample_term_msg(
                "did:ma:owner",
                "did:ma:runtime#lamp",
                Value::list(vec![
                    Value::symbol(":prop"),
                    Value::str("visible"),
                    Value::str("false"),
                ]),
            )),
        );
        // The parent handshake is already confirmed, so only the prop change
        // itself re-announces.
        eval_all("(set! parent-confirmed? #t)", &env).unwrap();
        eval_all("(on-message prop_msg)", &env).unwrap();

        // The change re-announces to the parent room so its stored child ctx
        // reflects the new visibility and :look stops publishing the child.
        assert_eq!(
            eval_all("(car (get-prop \"sent-term:1\"))", &env).unwrap(),
            Value::symbol(":parent"),
        );
        assert_eq!(
            eval_str(
                "(ctx-text (car (cdr (get-prop \"sent-term:1\"))) \"visible\")",
                &env
            ),
            "false"
        );
        assert_eq!(
            eval_all(
                "(map-ref (car (cdr (get-prop \"sent-term:1\"))) \"fixed\")",
                &env
            )
            .unwrap(),
            Value::Bool(false)
        );
        assert_eq!(
            eval_all("(get-prop \"reply-term:1\")", &env).unwrap(),
            Value::symbol(":ok"),
        );
    }

    #[test]
    fn thing_fixed_prop_update_announces_updated_ctx_to_parent() {
        let env = thing_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#lamp".to_string());
        crate::state::set_config(config);

        eval_all(
            r#"
            (set-prop! "parent" "did:ma:runtime#room")
            (set-prop! "owner" "did:ma:owner")
            (set-prop! "name" "lamp")
            (set-prop! "nick" "lamp")
            (set-prop! "description" "A brass lamp.")
            "#,
            &env,
        )
        .unwrap();
        env.define(
            Rc::from("prop_msg"),
            Value::Msg(sample_term_msg(
                "did:ma:owner",
                "did:ma:runtime#lamp",
                Value::list(vec![
                    Value::symbol(":prop"),
                    Value::str("fixed"),
                    Value::str("true"),
                ]),
            )),
        );
        // The parent handshake is already confirmed, so only the prop change
        // itself re-announces.
        eval_all("(set! parent-confirmed? #t)", &env).unwrap();
        eval_all("(on-message prop_msg)", &env).unwrap();

        // The change re-announces to the parent room so its stored child ctx
        // reflects the new fixed state (relocation gates read it actor-side).
        assert_eq!(
            eval_all("(car (get-prop \"sent-term:1\"))", &env).unwrap(),
            Value::symbol(":parent"),
        );
        assert_eq!(
            eval_all(
                "(map-ref (car (cdr (get-prop \"sent-term:1\"))) \"fixed\")",
                &env
            )
            .unwrap(),
            Value::Bool(true)
        );
        assert_eq!(
            eval_all("(get-prop \"reply-term:1\")", &env).unwrap(),
            Value::symbol(":ok"),
        );
    }

    #[test]
    fn node_reannounces_a_dropped_startup_handshake_until_confirmed() {
        let env = thing_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#lamp".to_string());
        crate::state::set_config(config);

        eval_all(
            r#"
            (set-prop! "parent" "did:ma:runtime#inventory")
            (set-prop! "name" "lamp")
            (set-prop! "nick" "lamp")
            (set-prop! "description" "A brass lamp.")
            "#,
            &env,
        )
        .unwrap();
        env.define(
            Rc::from("silent_msg"),
            Value::Msg(sample_term_msg(
                "did:ma:runtime#scheduler",
                "did:ma:runtime#lamp",
                Value::symbol(":noop"),
            )),
        );

        // Nothing has acknowledged the swallowed :start announcement, so an
        // ordinary message retries it before doing anything else.
        eval_all("(on-message silent_msg)", &env).unwrap();
        assert_eq!(eval_int("(get-prop \"sent-count\")", &env), 1);
        assert_eq!(
            eval_str("(get-prop \"sent-target:1\")", &env),
            "did:ma:runtime#inventory"
        );
        assert!(eval_bool(
            "(equal? (car (get-prop \"sent-term:1\")) :parent)",
            &env
        ));

        // The parent now acknowledges; the retry stops for good.
        let ack_ctx = eval_all(
            r#"(make-map "actor" "did:ma:runtime#lamp"
                          "parent" "did:ma:runtime#inventory"
                          "kind" "thing"
                          "protocol" "/ma/thing/0.0.1"
                          "name" "lamp"
                          "nick" "lamp"
                          "description" "A brass lamp.")"#,
            &env,
        )
        .unwrap();
        env.define(
            Rc::from("ack_msg"),
            Value::Msg(sample_term_msg(
                "did:ma:runtime#inventory",
                "did:ma:runtime#lamp",
                Value::list(vec![Value::symbol(":child"), ack_ctx]),
            )),
        );
        eval_all("(on-message ack_msg)", &env).unwrap();
        assert!(eval_bool("parent-confirmed?", &env));

        eval_all("(on-message silent_msg)", &env).unwrap();
        assert_eq!(eval_int("(get-prop \"sent-count\")", &env), 1);
    }

    #[test]
    fn node_start_discards_a_stale_pending_target() {
        let env = thing_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#lamp".to_string());
        crate::state::set_config(config);

        eval_all(
            r#"
            (set-prop! "parent" "did:ma:runtime#inventory")
            (set-node-pending-parent! "did:ma:runtime#garden")
            (on-signal :start)
            "#,
            &env,
        )
        .unwrap();

        // A fresh load cannot resume the previous process's in-flight move, so
        // the stale target is dropped and the committed parent is re-announced.
        assert_eq!(eval_str("(node-pending-parent)", &env), "");
        assert_eq!(
            eval_str("(get-prop \"sent-target:1\")", &env),
            "did:ma:runtime#inventory"
        );
    }

    #[test]
    fn agent_owner_can_update_name_with_prop() {
        let env = agent_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#duckie".to_string());
        crate::state::set_config(config);

        eval_all(
            r#"
            (set-prop! "owner" "did:ma:owner")
            (set-prop! "name" "Rubber Duckie")
            "#,
            &env,
        )
        .unwrap();
        env.define(
            Rc::from("prop_msg"),
            Value::Msg(sample_term_msg(
                "did:ma:owner",
                "did:ma:runtime#duckie",
                Value::list(vec![
                    Value::symbol(":prop"),
                    Value::str("name"),
                    Value::str("Burnin' rubber duck"),
                ]),
            )),
        );
        eval_all("(on-message prop_msg)", &env).unwrap();

        assert_eq!(eval_str("(name)", &env), "Burnin' rubber duck");
        assert_eq!(
            eval_all("(get-prop \"reply-term:1\")", &env).unwrap(),
            Value::symbol(":ok"),
        );
    }

    #[test]
    fn room_ctx_prop_updates_announce_updated_ctx_to_root() {
        let env = room_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#room".to_string());
        crate::state::set_config(config);

        eval_all(
            r#"
            (set-init-prop! "parent" "did:ma:runtime#root")
            (set-init-prop! "name" "Harbour")
            (set-init-prop! "nick" "harbour")
            (set-init-prop! "description" "A quiet harbour.")
            "#,
            &env,
        )
        .unwrap();

        eval_all("(flush-ctx-prop-changes!)", &env).unwrap();
        assert!(eval_bool("(not (has-prop? \"sent-count\"))", &env));
        eval_all("(set-node-prop! \"name\" \"Old Harbour\")", &env).unwrap();
        eval_all("(flush-ctx-prop-changes!)", &env).unwrap();
        assert_eq!(eval_int("(get-prop \"sent-count\")", &env), 1);
        eval_all("(set-node-prop! \"nick\" \"old harbour\")", &env).unwrap();
        eval_all("(flush-ctx-prop-changes!)", &env).unwrap();
        assert_eq!(eval_int("(get-prop \"sent-count\")", &env), 2);
        eval_all(
            "(set-node-prop! \"description\" \"A weathered harbour.\")",
            &env,
        )
        .unwrap();
        eval_all("(flush-ctx-prop-changes!)", &env).unwrap();
        assert_eq!(eval_int("(get-prop \"sent-count\")", &env), 3);
        for index in 1..=3 {
            assert_eq!(
                eval_str(&format!("(get-prop \"sent-target:{index}\")"), &env),
                "did:ma:runtime#root"
            );
            assert_eq!(
                eval_all(&format!("(car (get-prop \"sent-term:{index}\"))"), &env).unwrap(),
                Value::symbol(":parent")
            );
        }
        assert_eq!(
            eval_str(
                "(ctx-text (car (cdr (get-prop \"sent-term:1\"))) \"name\")",
                &env
            ),
            "Old Harbour"
        );
        assert_eq!(
            eval_str(
                "(ctx-text (car (cdr (get-prop \"sent-term:2\"))) \"nick\")",
                &env
            ),
            "old harbour"
        );
        assert_eq!(
            eval_str(
                "(ctx-text (car (cdr (get-prop \"sent-term:3\"))) \"description\")",
                &env
            ),
            "A weathered harbour."
        );
    }

    #[test]
    fn thing_recycle_requires_owner_via_parent_and_ends_entity() {
        let env = thing_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#lamp".to_string());
        crate::state::set_config(config);
        env.define(
            Rc::from("parent_msg"),
            Value::Msg(sample_msg("did:ma:runtime#room", "did:ma:runtime#lamp")),
        );

        eval_all(
            r#"
            (set-prop! "owner" "did:ma:owner")
            (set-prop! "parent" "did:ma:runtime#room")
            (set-prop! "name" "lamp")
            (set-prop! "nick" "brass lamp")
            (set-prop! "description" "A warm brass lamp.")
            ((find-method :recycle) (list "did:ma:intruder") parent_msg)
            ((find-method :recycle) (list "did:ma:owner") parent_msg)
            "#,
            &env,
        )
        .unwrap();

        assert_eq!(eval_str("(node-parent)", &env), "");
        assert_eq!(eval_str("(get-prop \"ended\")", &env), "yes");
        assert_eq!(eval_int("(get-prop \"sent-count\")", &env), 1);
        assert_eq!(
            eval_str("(get-prop \"sent-target:1\")", &env),
            "did:ma:runtime#room"
        );
        assert_eq!(
            eval_all("(car (get-prop \"sent-term:1\"))", &env).unwrap(),
            Value::symbol(":parent")
        );
        assert_eq!(
            eval_str(
                "(ctx-text (car (cdr (get-prop \"sent-term:1\"))) \"actor\")",
                &env
            ),
            "did:ma:runtime#lamp"
        );
        assert_eq!(
            eval_str(
                "(ctx-text (car (cdr (get-prop \"sent-term:1\"))) \"parent\")",
                &env
            ),
            ""
        );
        assert_eq!(eval_int("(get-prop \"reply-count\")", &env), 2);
        assert_eq!(
            eval_all("(get-prop \"reply-term:1\")", &env).unwrap(),
            Value::list(vec![
                Value::symbol(":error"),
                Value::str("only owner may recycle this thing"),
            ])
        );
        assert_eq!(
            eval_all("(get-prop \"reply-term:2\")", &env).unwrap(),
            Value::list(vec![Value::symbol(":ok"), Value::str("recycled")])
        );
    }

    #[test]
    fn thing_owner_can_recycle_directly_without_parent_proxy() {
        let env = thing_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#lamp".to_string());
        crate::state::set_config(config);
        env.define(
            Rc::from("owner_msg"),
            Value::Msg(sample_msg("did:ma:owner", "did:ma:runtime#lamp")),
        );

        eval_all(
            r#"
            (set-prop! "owner" "did:ma:owner")
            (set-prop! "parent" "did:ma:runtime#room")
            ((find-method :recycle) '() owner_msg)
            "#,
            &env,
        )
        .unwrap();

        assert_eq!(eval_str("(node-parent)", &env), "");
        assert_eq!(eval_str("(get-prop \"ended\")", &env), "yes");
        assert_eq!(
            eval_all("(get-prop \"reply-term:1\")", &env).unwrap(),
            Value::list(vec![Value::symbol(":ok"), Value::str("recycled")])
        );
    }

    #[test]
    fn node_shutdown_says_goodbye_without_clearing_its_parent() {
        let env = thing_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#lamp".to_string());
        crate::state::set_config(config);

        eval_all(
            r#"
            (set-prop! "parent" "did:ma:runtime#room")
            (set-prop! "name" "lamp")
            (set-prop! "nick" "brass lamp")
            (set-prop! "description" "A warm brass lamp.")
            (on-signal :shutdown)
            "#,
            &env,
        )
        .unwrap();

        assert_eq!(eval_str("(node-parent)", &env), "did:ma:runtime#room");
        assert_eq!(eval_int("(get-prop \"sent-count\")", &env), 1);
        assert_eq!(
            eval_str("(get-prop \"sent-target:1\")", &env),
            "did:ma:runtime#room"
        );
        assert_eq!(
            eval_all("(get-prop \"sent-term:1\")", &env).unwrap(),
            Value::list(vec![
                Value::symbol(":parent"),
                eval_all("(map-set (node-ctx-for-parent \"\") \"parent\" \"\")", &env).unwrap(),
            ])
        );
    }

    #[test]
    fn thing_owner_can_drop_orphan_into_room() {
        let env = thing_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#lamp".to_string());
        crate::state::set_config(config);
        env.define(
            Rc::from("owner_msg"),
            Value::Msg(sample_term_msg(
                "did:ma:owner",
                "did:ma:runtime#lamp",
                Value::symbol(":set-parent"),
            )),
        );

        eval_all(
            r#"
            (set-prop! "owner" "did:ma:owner")
            (set-prop! "name" "lamp")
            (set-prop! "nick" "brass lamp")
            (set-prop! "description" "A warm brass lamp.")
            ((find-method :set-parent) (list "did:ma:runtime#room") owner_msg)
            "#,
            &env,
        )
        .unwrap();

        assert_eq!(eval_str("(node-parent)", &env), "");
        assert_eq!(
            eval_str("(get-prop \"sent-target:1\")", &env),
            "did:ma:runtime#room"
        );
        assert_eq!(
            eval_str(
                "(ctx-text (car (cdr (get-prop \"sent-term:1\"))) \"actor\")",
                &env
            ),
            "did:ma:runtime#lamp"
        );
        assert_eq!(
            eval_all("(get-prop \"reply-term:1\")", &env).unwrap(),
            Value::list(vec![
                Value::symbol(":ok"),
                Value::str("set-parent requested")
            ])
        );
    }

    #[test]
    fn thing_unowned_can_be_reparented_without_claiming_it() {
        let env = thing_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#lamp".to_string());
        crate::state::set_config(config);
        env.define(
            Rc::from("stranger_msg"),
            Value::Msg(sample_term_msg(
                "did:ma:stranger",
                "did:ma:runtime#lamp",
                Value::symbol(":set-parent"),
            )),
        );

        eval_all(
            r#"
            (set-prop! "parent" "did:ma:runtime#room")
            (set-prop! "name" "lamp")
            (set-prop! "nick" "brass lamp")
            (set-prop! "description" "A warm brass lamp.")
            ((find-method :set-parent) (list "did:ma:runtime#inventory") stranger_msg)
            "#,
            &env,
        )
        .unwrap();

        assert_eq!(
            eval_all("(get-prop \"owner\")", &env).unwrap(),
            Value::Bool(false)
        );
        assert_eq!(
            eval_all("(get-prop \"reply-term:1\")", &env).unwrap(),
            Value::list(vec![
                Value::symbol(":ok"),
                Value::str("set-parent requested")
            ])
        );
    }

    #[test]
    fn thing_unowned_can_be_held_directly_by_a_stranger() {
        let env = thing_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#lamp".to_string());
        crate::state::set_config(config);
        env.define(
            Rc::from("stranger_msg"),
            Value::Msg(sample_term_msg(
                "did:ma:stranger",
                "did:ma:runtime#lamp",
                Value::symbol(":hold"),
            )),
        );

        eval_all(
            r#"
            (set-prop! "parent" "did:ma:runtime#room")
            (set-prop! "name" "lamp")
            (set-prop! "nick" "brass lamp")
            (set-prop! "description" "A warm brass lamp.")
            ((find-method :hold) '() stranger_msg)
            "#,
            &env,
        )
        .unwrap();

        assert!(eval_bool("(not (get-prop \"owner\"))", &env));
        assert_eq!(
            eval_str("(get-prop \"sent-target:1\")", &env),
            "did:ma:stranger"
        );
        assert_eq!(
            eval_all("(get-prop \"reply-term:1\")", &env).unwrap(),
            Value::list(vec![Value::symbol(":ok"), Value::str("hold requested")])
        );
    }

    #[test]
    fn thing_owned_by_another_can_still_be_held_by_anyone_in_room() {
        let env = thing_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#lamp".to_string());
        crate::state::set_config(config);
        env.define(
            Rc::from("stranger_msg"),
            Value::Msg(sample_term_msg(
                "did:ma:stranger",
                "did:ma:runtime#lamp",
                Value::symbol(":hold"),
            )),
        );

        eval_all(
            r#"
            (set-prop! "owner" "did:ma:owner")
            (set-prop! "name" "lamp")
            (set-prop! "nick" "brass lamp")
            (set-prop! "description" "A warm brass lamp.")
            ((find-method :hold) '() stranger_msg)
            "#,
            &env,
        )
        .unwrap();

        assert_eq!(eval_str("(get-prop \"owner\")", &env), "did:ma:owner");
        assert_eq!(
            eval_all("(get-prop \"reply-term:1\")", &env).unwrap(),
            Value::list(vec![Value::symbol(":ok"), Value::str("hold requested")])
        );
    }

    #[test]
    fn thing_owned_by_another_can_still_be_dropped_by_its_current_holder() {
        // Parenting != ownership: whoever currently holds/carries a thing
        // (its parent) may relocate it further, even if someone else owns
        // it — regression test for the removed "only owner may set-parent
        // this actor" gate that used to block exactly this.
        let env = thing_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#lamp".to_string());
        crate::state::set_config(config);
        env.define(
            Rc::from("holder_msg"),
            Value::Msg(sample_term_msg(
                "did:ma:holder",
                "did:ma:runtime#lamp",
                Value::symbol(":set-parent"),
            )),
        );

        eval_all(
            r#"
            (set-prop! "owner" "did:ma:owner")
            (set-prop! "parent" "did:ma:holder")
            (set-prop! "name" "lamp")
            (set-prop! "nick" "brass lamp")
            (set-prop! "description" "A warm brass lamp.")
            ((find-method :set-parent) (list "did:ma:runtime#room") holder_msg)
            "#,
            &env,
        )
        .unwrap();

        assert_eq!(eval_str("(get-prop \"owner\")", &env), "did:ma:owner");
        assert_eq!(
            eval_all("(get-prop \"reply-term:1\")", &env).unwrap(),
            Value::list(vec![
                Value::symbol(":ok"),
                Value::str("set-parent requested")
            ])
        );
    }

    #[test]
    fn thing_hold_refuses_and_resyncs_when_caller_not_in_room_children() {
        let env = thing_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#lamp".to_string());
        crate::state::set_config(config);
        env.define(
            Rc::from("stranger_msg"),
            Value::Msg(sample_term_msg(
                "did:ma:stranger",
                "did:ma:runtime#lamp",
                Value::symbol(":hold"),
            )),
        );

        eval_all(
            r#"
            (set-prop! "parent" "did:ma:runtime#room")
            (set-prop! "name" "lamp")
            (set-prop! "nick" "brass lamp")
            (set-prop! "description" "A warm brass lamp.")
            (set-parent-ctx!
              (make-map "actor" "did:ma:runtime#lamp"
                        "parent" "did:ma:runtime#room"
                        "parent-ctx" (make-map "kind" "room"
                                               "children" (make-map "did:ma:other"
                                                                     (make-map "actor" "did:ma:other")))))
            ((find-method :hold) '() stranger_msg)
            "#,
            &env,
        )
        .unwrap();

        assert_eq!(
            eval_all("(get-prop \"reply-term:1\")", &env).unwrap(),
            Value::list(vec![
                Value::symbol(":error"),
                Value::str("hold refused: not in the same room, try again")
            ])
        );
        assert_eq!(
            eval_str("(get-prop \"sent-target:1\")", &env),
            "did:ma:runtime#room"
        );
        assert!(eval_bool(
            "(equal? (car (get-prop \"sent-term:1\")) :parent)",
            &env
        ));
    }

    #[test]
    fn thing_hold_succeeds_when_caller_is_in_room_children() {
        let env = thing_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#lamp".to_string());
        crate::state::set_config(config);
        env.define(
            Rc::from("stranger_msg"),
            Value::Msg(sample_term_msg(
                "did:ma:stranger",
                "did:ma:runtime#lamp",
                Value::symbol(":hold"),
            )),
        );

        eval_all(
            r#"
            (set-prop! "parent" "did:ma:runtime#room")
            (set-prop! "name" "lamp")
            (set-prop! "nick" "brass lamp")
            (set-prop! "description" "A warm brass lamp.")
            (set-parent-ctx!
              (make-map "actor" "did:ma:runtime#lamp"
                        "parent" "did:ma:runtime#room"
                        "parent-ctx" (make-map "kind" "room"
                                               "children" (make-map "did:ma:stranger"
                                                                     (make-map "actor" "did:ma:stranger")))))
            ((find-method :hold) '() stranger_msg)
            "#,
            &env,
        )
        .unwrap();

        assert!(eval_bool("(not (get-prop \"owner\"))", &env));
        assert_eq!(
            eval_all("(get-prop \"reply-term:1\")", &env).unwrap(),
            Value::list(vec![Value::symbol(":ok"), Value::str("hold requested")])
        );
    }

    #[test]
    fn room_drop_checks_caller_in_room_and_capacity() {
        let env = room_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#room".to_string());
        crate::state::set_config(config);
        env.define(
            Rc::from("msg"),
            Value::Msg(sample_msg("did:ma:avatar", "did:ma:runtime#room")),
        );

        // no item arg
        eval_all("((find-method :drop) '() msg)", &env).unwrap();
        assert_eq!(
            eval_all("(get-prop \"reply-term:1\")", &env).unwrap(),
            Value::list(vec![
                Value::symbol(":error"),
                Value::str("usage: :drop <item-did-url>")
            ])
        );

        // caller not in room children
        eval_all(
            "((find-method :drop) (list \"did:ma:item#lamp\") msg)",
            &env,
        )
        .unwrap();
        assert_eq!(
            eval_all("(get-prop \"reply-term:2\")", &env).unwrap(),
            Value::list(vec![Value::symbol(":error"), Value::str("not in room")])
        );

        // register avatar as occupant, then drop succeeds
        eval_all(
            r#"(remember-child! (make-map "actor" "did:ma:avatar" "parent" "did:ma:runtime#room" "kind" "agent"))"#,
            &env,
        ).unwrap();
        eval_all(
            "((find-method :drop) (list \"did:ma:item#lamp\") msg)",
            &env,
        )
        .unwrap();
        assert_eq!(
            eval_all("(get-prop \"reply-term:3\")", &env).unwrap(),
            Value::symbol(":ok")
        );

        // room full
        eval_all(r#"(set-prop! "max-children" "0")"#, &env).unwrap();
        eval_all(
            "((find-method :drop) (list \"did:ma:item#lamp\") msg)",
            &env,
        )
        .unwrap();
        assert_eq!(
            eval_all("(get-prop \"reply-term:4\")", &env).unwrap(),
            Value::list(vec![Value::symbol(":error"), Value::str("room is full")])
        );
    }

    #[test]
    fn container_lock_allows_owner_or_current_secret_to_unlock() {
        let env = container_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#bag".to_string());
        crate::state::set_config(config);
        env.define(
            Rc::from("owner_msg"),
            Value::Msg(sample_msg("did:ma:owner", "did:ma:runtime#bag")),
        );
        env.define(
            Rc::from("guest_msg"),
            Value::Msg(sample_msg("did:ma:guest", "did:ma:runtime#bag")),
        );

        eval_all(
            r#"
            ((find-method :lock) '() owner_msg)
            ((find-method :claim) '() owner_msg)
            ((find-method :lock) (list "supersecret") owner_msg)
            ((find-method :contents?) '() owner_msg)
            ((find-method :unlock) (list "wrong") guest_msg)
            ((find-method :unlock) (list "supersecret") guest_msg)
            ((find-method :lock) (list "newsecret") owner_msg)
            ((find-method :unlock) (list "supersecret") guest_msg)
            ((find-method :unlock) (list "newsecret") guest_msg)
            ((find-method :lock) '() owner_msg)
            ((find-method :contents?) '() owner_msg)
            ((find-method :unlock) '() owner_msg)
            "#,
            &env,
        )
        .unwrap();

        assert_eq!(eval_str("(get-prop \"owner\")", &env), "did:ma:owner");
        assert_eq!(eval_str("(get-prop \"lock-secret\")", &env), "newsecret");
        assert_eq!(eval_int("(get-prop \"reply-count\")", &env), 12);
        assert_eq!(
            eval_all("(get-prop \"reply-term:1\")", &env).unwrap(),
            Value::list(vec![
                Value::symbol(":error"),
                Value::str("only owner may lock this container")
            ])
        );
        assert_eq!(
            eval_all("(get-prop \"reply-term:2\")", &env).unwrap(),
            Value::list(vec![Value::symbol(":ok"), Value::str("claimed")])
        );
        assert_eq!(
            eval_all("(get-prop \"reply-term:3\")", &env).unwrap(),
            Value::list(vec![Value::symbol(":ok"), Value::str("locked")])
        );
        assert_eq!(
            eval_all("(get-prop \"reply-term:4\")", &env).unwrap(),
            Value::list(vec![
                Value::symbol(":error"),
                Value::str("The container is locked.")
            ])
        );
        assert_eq!(
            eval_all("(get-prop \"reply-term:5\")", &env).unwrap(),
            Value::list(vec![
                Value::symbol(":error"),
                Value::str("only owner or lock secret may unlock this container")
            ])
        );
        assert_eq!(
            eval_all("(get-prop \"reply-term:7\")", &env).unwrap(),
            Value::list(vec![Value::symbol(":ok"), Value::str("locked")])
        );
        assert_eq!(
            eval_all("(get-prop \"reply-term:8\")", &env).unwrap(),
            Value::list(vec![
                Value::symbol(":error"),
                Value::str("only owner or lock secret may unlock this container")
            ])
        );
        assert_eq!(
            eval_all("(get-prop \"reply-term:9\")", &env).unwrap(),
            Value::list(vec![Value::symbol(":ok"), Value::str("unlocked")])
        );
        assert_eq!(
            eval_all("(get-prop \"reply-term:11\")", &env).unwrap(),
            Value::list(vec![
                Value::symbol(":error"),
                Value::str("The container is locked.")
            ])
        );
        assert_eq!(
            eval_all("(get-prop \"reply-term:12\")", &env).unwrap(),
            Value::list(vec![Value::symbol(":ok"), Value::str("unlocked")])
        );
    }

    #[test]
    fn container_prop_uses_shared_node_handler_with_locked_message_key() {
        let env = container_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#bag".to_string());
        crate::state::set_config(config);
        eval_all(r#"(set-prop! "owner" "did:ma:owner")"#, &env).unwrap();

        env.define(
            Rc::from("owner_msg"),
            Value::Msg(sample_term_msg(
                "did:ma:owner",
                "did:ma:runtime#bag",
                Value::list(vec![
                    Value::symbol(":prop"),
                    Value::str("locked-message"),
                    Value::str("Do not touch."),
                ]),
            )),
        );
        eval_all("(on-message owner_msg)", &env).unwrap();
        assert_eq!(
            eval_all("(get-prop \"reply-term:1\")", &env).unwrap(),
            Value::symbol(":ok")
        );
        assert_eq!(
            eval_str("(get-prop \"locked-message\")", &env),
            "Do not touch."
        );

        // Any key is settable — the owner defines props on their own actor.
        env.define(
            Rc::from("custom_msg"),
            Value::Msg(sample_term_msg(
                "did:ma:owner",
                "did:ma:runtime#bag",
                Value::list(vec![
                    Value::symbol(":prop"),
                    Value::str("custom-note"),
                    Value::str("a bag of holding"),
                ]),
            )),
        );
        eval_all("(on-message custom_msg)", &env).unwrap();
        assert_eq!(
            eval_all("(get-prop \"reply-term:2\")", &env).unwrap(),
            Value::symbol(":ok")
        );
        assert_eq!(
            eval_str("(get-prop \"custom-note\")", &env),
            "a bag of holding"
        );

        // Protocol-managed props are protected even from the owner.
        env.define(
            Rc::from("protected_owner_msg"),
            Value::Msg(sample_term_msg(
                "did:ma:owner",
                "did:ma:runtime#bag",
                Value::list(vec![
                    Value::symbol(":prop"),
                    Value::str("owner"),
                    Value::str("did:ma:other"),
                ]),
            )),
        );
        eval_all("(on-message protected_owner_msg)", &env).unwrap();
        assert_eq!(
            eval_all("(get-prop \"reply-term:3\")", &env).unwrap(),
            Value::list(vec![
                Value::symbol(":error"),
                Value::str("owner is a protected prop")
            ])
        );
        assert_eq!(eval_str("(get-prop \"owner\")", &env), "did:ma:owner");

        env.define(
            Rc::from("protected_children_msg"),
            Value::Msg(sample_term_msg(
                "did:ma:owner",
                "did:ma:runtime#bag",
                Value::list(vec![Value::symbol(":prop"), Value::str("children")]),
            )),
        );
        eval_all("(on-message protected_children_msg)", &env).unwrap();
        assert_eq!(
            eval_all("(car (get-prop \"reply-term:4\"))", &env).unwrap(),
            Value::symbol(":error")
        );
        assert!(eval_bool("(not (has-prop? \"children\"))", &env));

        // A non-owner cannot edit container props; the shared gate refuses.
        env.define(
            Rc::from("guest_msg"),
            Value::Msg(sample_term_msg(
                "did:ma:guest",
                "did:ma:runtime#bag",
                Value::list(vec![Value::symbol(":prop"), Value::str("nick")]),
            )),
        );
        eval_all("(on-message guest_msg)", &env).unwrap();
        assert_eq!(
            eval_all("(car (get-prop \"reply-term:5\"))", &env).unwrap(),
            Value::symbol(":error")
        );
    }

    #[test]
    fn container_contents_reflect_admitted_and_departed_children() {
        // :put-in/:take-from no longer exist — items admit themselves into a
        // container via the generic :parent/:child handshake (:set-parent on
        // the item side), and :contents? reads container.ma's live children-map.
        // This exercises that wiring
        // directly, without re-testing the handshake itself (already covered
        // by the node_* admission/departure tests).
        let env = container_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#bag".to_string());
        crate::state::set_config(config);
        assert!(!eval_bool(
            "(map-has-key? (container-ctx) \"contents\")",
            &env
        ));
        let child_ctx = eval_all(
            r#"
            (map-set
              (map-set
                (map-set
                  (map-set
                    (map-set
                                            (map-set
                                                (map-set (make-map) "actor" "did:ma:runtime#lamp")
                                                "kind" "thing")
                                            "protocol" "/ma/thing/0.0.1")
                                        "parent" "did:ma:runtime#bag")
                  "name" "lamp")
                "nick" "brass lamp")
              "description" "A warm brass lamp.")
            "#,
            &env,
        )
        .unwrap();
        env.define(Rc::from("child_ctx"), child_ctx.clone());
        env.define(
            Rc::from("parent_msg"),
            Value::Msg(sample_term_msg(
                "did:ma:runtime#lamp",
                "did:ma:runtime#bag",
                Value::list(vec![Value::symbol(":parent"), child_ctx.clone()]),
            )),
        );

        eval_all("(on-message parent_msg)", &env).unwrap();
        eval_all("((find-method :contents?) '() parent_msg)", &env).unwrap();

        let departure_ctx = eval_all(
            r#"
            (map-set
              (map-set
                (map-set
                  (map-set
                    (map-set
                                            (map-set
                                                (map-set (make-map) "actor" "did:ma:runtime#lamp")
                                                "kind" "thing")
                                            "protocol" "/ma/thing/0.0.1")
                                        "parent" "")
                  "name" "lamp")
                "nick" "brass lamp")
              "description" "A warm brass lamp.")
            "#,
            &env,
        )
        .unwrap();
        env.define(
            Rc::from("departure_msg"),
            Value::Msg(sample_term_msg(
                "did:ma:runtime#lamp",
                "did:ma:runtime#bag",
                Value::list(vec![Value::symbol(":parent"), departure_ctx]),
            )),
        );
        eval_all("(on-message departure_msg)", &env).unwrap();
        eval_all("((find-method :contents?) '() parent_msg)", &env).unwrap();

        assert_eq!(
            eval_all("(get-prop \"reply-term:2\")", &env).unwrap(),
            Value::list(vec![Value::symbol(":ok"), Value::list(vec![child_ctx])])
        );
        assert_eq!(
            eval_all("(get-prop \"reply-term:4\")", &env).unwrap(),
            Value::list(vec![Value::symbol(":ok"), Value::list(vec![])])
        );
    }

    #[test]
    fn container_admits_child_proposing_the_same_here() {
        let env = container_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#bag".to_string());
        crate::state::set_config(config);
        eval_all(r#"(set-prop! "here" "did:ma:runtime#room")"#, &env).unwrap();
        let child_ctx = eval_all(
            r#"
            (make-map "actor" "did:ma:runtime#lamp"
                      "kind" "thing"
                      "protocol" "/ma/thing/0.0.1"
                      "parent" "did:ma:runtime#bag"
                      "name" "lamp"
                      "nick" "brass lamp"
                      "description" "A warm brass lamp."
                      "here" "did:ma:runtime#room")
            "#,
            &env,
        )
        .unwrap();
        env.define(
            Rc::from("parent_msg"),
            Value::Msg(sample_term_msg(
                "did:ma:runtime#lamp",
                "did:ma:runtime#bag",
                Value::list(vec![Value::symbol(":parent"), child_ctx]),
            )),
        );

        eval_all("(on-message parent_msg)", &env).unwrap();

        assert_eq!(
            eval_all("(get-prop \"reply-term:1\")", &env).unwrap(),
            Value::symbol(":ok")
        );
        assert!(eval_bool(
            r#"(map? (child-ctx "did:ma:runtime#lamp"))"#,
            &env
        ));
    }

    #[test]
    fn container_refuses_child_proposing_a_different_here() {
        let env = container_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#bag".to_string());
        crate::state::set_config(config);
        eval_all(r#"(set-prop! "here" "did:ma:runtime#room-a")"#, &env).unwrap();
        let child_ctx = eval_all(
            r#"
            (make-map "actor" "did:ma:runtime#lamp"
                      "kind" "thing"
                      "protocol" "/ma/thing/0.0.1"
                      "parent" "did:ma:runtime#bag"
                      "name" "lamp"
                      "nick" "brass lamp"
                      "description" "A warm brass lamp."
                      "here" "did:ma:runtime#room-b")
            "#,
            &env,
        )
        .unwrap();
        env.define(
            Rc::from("parent_msg"),
            Value::Msg(sample_term_msg(
                "did:ma:runtime#lamp",
                "did:ma:runtime#bag",
                Value::list(vec![Value::symbol(":parent"), child_ctx]),
            )),
        );

        eval_all("(on-message parent_msg)", &env).unwrap();

        assert_eq!(
            eval_all("(get-prop \"reply-term:1\")", &env).unwrap(),
            Value::list(vec![
                Value::symbol(":error"),
                Value::str("not in the same room")
            ])
        );
        assert!(eval_bool(
            r#"(not (child-ctx "did:ma:runtime#lamp"))"#,
            &env
        ));
    }

    #[test]
    fn container_admission_refuses_proposed_child_when_locked_or_closed() {
        // A forged entity is born into its forger's hand, never into a
        // container, so this gate is the ordinary :parent admission that a
        // `put` proposal also lands on: the container's locked/closed state
        // refuses any child proposing itself — the final put simply fails.
        let env = container_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#bag".to_string());
        crate::state::set_config(config);
        let child_ctx = eval_all(
            r#"
            (make-map "actor" "did:ma:runtime#lamp"
                      "kind" "thing"
                      "protocol" "/ma/thing/0.0.1"
                      "parent" "did:ma:runtime#bag"
                      "name" "lamp"
                      "nick" "brass lamp"
                      "description" "A warm brass lamp.")
            "#,
            &env,
        )
        .unwrap();

        // Locked: placement refused, child not admitted.
        eval_all(r#"(set-prop! "locked" "true")"#, &env).unwrap();
        env.define(
            Rc::from("msg"),
            Value::Msg(sample_term_msg(
                "did:ma:runtime#lamp",
                "did:ma:runtime#bag",
                Value::list(vec![Value::symbol(":parent"), child_ctx.clone()]),
            )),
        );
        eval_all("(on-message msg)", &env).unwrap();

        assert_eq!(
            eval_all("(car (get-prop \"reply-term:1\"))", &env).unwrap(),
            Value::symbol(":error")
        );
        assert!(eval_bool(
            r#"(not (child-ctx "did:ma:runtime#lamp"))"#,
            &env
        ));

        // Closed: placement refused the same way.
        eval_all(
            r#"(set-prop! "locked" "false") (set-prop! "closed" "true")"#,
            &env,
        )
        .unwrap();
        env.define(
            Rc::from("msg2"),
            Value::Msg(sample_term_msg(
                "did:ma:runtime#lamp",
                "did:ma:runtime#bag",
                Value::list(vec![Value::symbol(":parent"), child_ctx]),
            )),
        );
        eval_all("(on-message msg2)", &env).unwrap();

        assert_eq!(
            eval_all("(car (get-prop \"reply-term:2\"))", &env).unwrap(),
            Value::symbol(":error")
        );
        assert!(eval_bool(
            r#"(not (child-ctx "did:ma:runtime#lamp"))"#,
            &env
        ));
    }

    #[test]
    fn container_admits_child_when_neither_side_has_here_yet() {
        // Neither the container nor the proposing child has been cascaded a
        // "here" yet (e.g. still being assembled) — both default to "", so
        // admission is not blocked by the same-room check.
        let env = container_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#bag".to_string());
        crate::state::set_config(config);
        let child_ctx = eval_all(
            r#"
            (make-map "actor" "did:ma:runtime#lamp"
                      "kind" "thing"
                      "protocol" "/ma/thing/0.0.1"
                      "parent" "did:ma:runtime#bag"
                      "name" "lamp"
                      "nick" "brass lamp"
                      "description" "A warm brass lamp.")
            "#,
            &env,
        )
        .unwrap();
        env.define(
            Rc::from("parent_msg"),
            Value::Msg(sample_term_msg(
                "did:ma:runtime#lamp",
                "did:ma:runtime#bag",
                Value::list(vec![Value::symbol(":parent"), child_ctx]),
            )),
        );

        eval_all("(on-message parent_msg)", &env).unwrap();

        assert_eq!(
            eval_all("(get-prop \"reply-term:1\")", &env).unwrap(),
            Value::symbol(":ok")
        );
        assert!(eval_bool(
            r#"(map? (child-ctx "did:ma:runtime#lamp"))"#,
            &env
        ));
    }

    #[test]
    fn node_ctx_for_parent_carries_current_here() {
        let env = thing_env();
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#lamp".to_string());
        crate::state::set_config(config);

        assert_eq!(
            eval_str(
                r#"(ctx-text (node-ctx-for-parent "did:ma:runtime#bag") "here")"#,
                &env
            ),
            ""
        );

        eval_all(r#"(set-prop! "here" "did:ma:runtime#room")"#, &env).unwrap();

        assert_eq!(
            eval_str(
                r#"(ctx-text (node-ctx-for-parent "did:ma:runtime#bag") "here")"#,
                &env
            ),
            "did:ma:runtime#room"
        );
    }

    #[test]
    fn container_contents_prune_dead_local_actor_urls() {
        let env = container_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#bag".to_string());
        crate::state::set_config(config);
        eval_all(
            r#"
            (define (ma-entity-exists? actor)
              (not (equal? actor "did:ma:runtime#dead")))
            (remember-child! (make-map "actor" "did:ma:runtime#dead"))
            (remember-child! (make-map "actor" "did:ma:elsewhere#remote"))
            "#,
            &env,
        )
        .unwrap();
        env.define(
            Rc::from("contents_msg"),
            Value::Msg(sample_msg("did:ma:owner", "did:ma:runtime#bag")),
        );

        eval_all("((find-method :contents?) '() contents_msg)", &env).unwrap();

        assert!(eval_bool(
            r#"(not (child-ctx "did:ma:runtime#dead"))"#,
            &env
        ));
        assert!(eval_bool(
            r#"(map? (child-ctx "did:ma:elsewhere#remote"))"#,
            &env
        ));
        assert_eq!(
            eval_all("(get-prop \"reply-term:1\")", &env).unwrap(),
            Value::list(vec![
                Value::symbol(":ok"),
                Value::list(vec![eval_all(
                    r#"(child-ctx "did:ma:elsewhere#remote")"#,
                    &env,
                )
                .unwrap()])
            ])
        );
    }

    #[test]
    fn thing_repeated_drop_repairs_stale_inventory_parent() {
        let env = thing_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#lamp".to_string());
        crate::state::set_config(config);

        eval_all(
            r#"
            (set-prop! "owner" "did:ma:did")
            (set-prop! "parent" "did:ma:runtime#room")
            (set-prop! "name" "lamp")
            (set-prop! "nick" "Aladdins lampe")
            (set-prop! "description" "A warm brass lamp.")
            "#,
            &env,
        )
        .unwrap();
        let stale_ctx =
            eval_all(r#"(node-ctx-for-parent "did:ma:runtime#inventory")"#, &env).unwrap();
        env.define(Rc::from("stale_ctx"), stale_ctx);
        env.define(
            Rc::from("inventory_msg"),
            Value::Msg(sample_term_msg(
                "did:ma:runtime#inventory",
                "did:ma:runtime#lamp",
                Value::symbol(":set-parent"),
            )),
        );

        eval_all(
            r#"
            ((find-method :set-parent)
             (list "did:ma:did" "did:ma:runtime#room" stale_ctx)
             inventory_msg)
            "#,
            &env,
        )
        .unwrap();

        assert_eq!(eval_int("(get-prop \"sent-count\")", &env), 2);
        assert_eq!(
            eval_str("(get-prop \"sent-target:1\")", &env),
            "did:ma:runtime#inventory"
        );
        assert_eq!(
            eval_str("(get-prop \"sent-target:2\")", &env),
            "did:ma:runtime#room"
        );
        assert_eq!(
            eval_all("(get-prop \"reply-term:1\")", &env).unwrap(),
            Value::list(vec![Value::symbol(":ok"), Value::str("drop requested")])
        );
    }

    #[test]
    fn container_owner_can_recover_orphan_parent_once() {
        let env = container_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#bag".to_string());
        crate::state::set_config(config);

        eval_all(
            r#"
            (set-prop! "owner" "did:ma:owner")
            (set-prop! "name" "bag")
            (set-prop! "nick" "canvas bag")
            (set-prop! "description" "A sturdy canvas bag.")
            "#,
            &env,
        )
        .unwrap();
        let parent_ctx = eval_all(
            r#"
            (map-set
              (map-set
                (map-set
                                    (map-set
                                        (map-set
                                            (map-set
                                                (map-set (make-map) "actor" "did:ma:runtime#bag")
                                                "kind" "container")
                                            "protocol" "/ma/container/0.0.1")
                                        "parent" "did:ma:runtime#room")
                  "name" "bag")
                "nick" "canvas bag")
              "description" "A sturdy canvas bag.")
            "#,
            &env,
        )
        .unwrap();
        env.define(
            Rc::from("owner_msg"),
            Value::Msg(sample_term_msg(
                "did:ma:runtime#room",
                "did:ma:runtime#bag",
                Value::list(vec![Value::symbol(":child"), parent_ctx]),
            )),
        );

        eval_all("(set-node-pending-parent! \"did:ma:runtime#room\")", &env).unwrap();
        eval_all("(on-message owner_msg)", &env).unwrap();

        assert_eq!(eval_str("(node-parent)", &env), "did:ma:runtime#room");
        assert_eq!(
            eval_all("(get-prop \"reply-term:1\")", &env).unwrap(),
            Value::symbol(":ok"),
        );
    }

    #[test]
    fn container_owner_can_drop_orphan_into_room() {
        let env = container_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#bag".to_string());
        crate::state::set_config(config);
        env.define(
            Rc::from("owner_msg"),
            Value::Msg(sample_term_msg(
                "did:ma:owner",
                "did:ma:runtime#bag",
                Value::symbol(":set-parent"),
            )),
        );

        eval_all(
            r#"
            (set-prop! "owner" "did:ma:owner")
            (set-prop! "name" "bag")
            (set-prop! "nick" "canvas bag")
            (set-prop! "description" "A sturdy canvas bag.")
            ((find-method :set-parent) (list "did:ma:runtime#room") owner_msg)
            "#,
            &env,
        )
        .unwrap();

        assert_eq!(eval_str("(node-parent)", &env), "");
        assert_eq!(
            eval_str("(get-prop \"sent-target:1\")", &env),
            "did:ma:runtime#room"
        );
        assert_eq!(
            eval_str(
                "(ctx-text (car (cdr (get-prop \"sent-term:1\"))) \"actor\")",
                &env
            ),
            "did:ma:runtime#bag"
        );
        assert_eq!(
            eval_all("(get-prop \"reply-term:1\")", &env).unwrap(),
            Value::list(vec![
                Value::symbol(":ok"),
                Value::str("set-parent requested")
            ])
        );
    }

    #[test]
    fn container_accepts_drop_delegation_from_inventory() {
        let env = container_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#bag".to_string());
        crate::state::set_config(config);

        eval_all(
            r#"
            (set-prop! "owner" "did:ma:did")
            (set-prop! "parent" "did:ma:runtime#inventory")
            (set-prop! "name" "bag")
            (set-prop! "nick" "Vadsekk")
            (set-prop! "description" "A sturdy canvas bag.")
            "#,
            &env,
        )
        .unwrap();
        let carried_ctx = eval_all("(container-ctx)", &env).unwrap();
        env.define(Rc::from("carried_ctx"), carried_ctx);
        env.define(
            Rc::from("inventory_msg"),
            Value::Msg(sample_term_msg(
                "did:ma:runtime#inventory",
                "did:ma:runtime#bag",
                Value::symbol(":set-parent"),
            )),
        );

        eval_all(
            r#"
            ((find-method :set-parent)
                (list "did:ma:did" "did:ma:runtime#room" carried_ctx)
                inventory_msg)
            "#,
            &env,
        )
        .unwrap();

        assert_eq!(eval_int("(get-prop \"sent-count\")", &env), 1);
        assert_eq!(
            eval_str("(get-prop \"sent-target:1\")", &env),
            "did:ma:runtime#room"
        );
        assert!(eval_bool(
            "(let ((term (get-prop \"sent-term:1\"))) (and (equal? (car term) :parent) (equal? (map-ref (car (cdr term)) \"parent\" \"\") \"did:ma:runtime#room\")))",
            &env,
        ));
        assert_eq!(
            eval_all("(get-prop \"reply-term:1\")", &env).unwrap(),
            Value::list(vec![
                Value::symbol(":ok"),
                Value::str("set-parent requested")
            ])
        );
    }

    #[test]
    fn container_commits_room_confirmation_and_notifies_inventory() {
        let env = container_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#bag".to_string());
        crate::state::set_config(config);

        eval_all(
            r#"
            (set-prop! "owner" "did:ma:did")
            (set-prop! "parent" "did:ma:runtime#inventory")
            (set-prop! "name" "bag")
            (set-prop! "nick" "Vadsekk")
            (set-prop! "description" "A sturdy canvas bag.")
            "#,
            &env,
        )
        .unwrap();
        let room_ctx =
            eval_all(r#"(container-ctx-for-parent "did:ma:runtime#room")"#, &env).unwrap();
        env.define(Rc::from("room_ctx"), room_ctx);
        env.define(
            Rc::from("room_msg"),
            Value::Msg(sample_term_msg(
                "did:ma:runtime#room",
                "did:ma:runtime#bag",
                Value::symbol(":child"),
            )),
        );

        eval_all("(set-node-pending-parent! \"did:ma:runtime#room\")", &env).unwrap();
        eval_all("((find-method :child) (list room_ctx) room_msg)", &env).unwrap();

        assert_eq!(eval_str("(node-parent)", &env), "did:ma:runtime#room");
        assert_eq!(eval_int("(get-prop \"sent-count\")", &env), 1);
        assert_eq!(
            eval_str("(get-prop \"sent-target:1\")", &env),
            "did:ma:runtime#inventory"
        );
        assert!(eval_bool(
            r#"(let ((ctx (car (cdr (get-prop "sent-term:1")))))
                 (and (equal? (car (get-prop "sent-term:1")) :parent)
                      (equal? (ctx-text ctx "actor") "did:ma:runtime#bag")
                      (equal? (ctx-text ctx "parent") "did:ma:runtime#room")))"#,
            &env,
        ));

        let first_sent_count = eval_int("(get-prop \"sent-count\")", &env);
        let first_reply_count = eval_int("(get-prop \"reply-count\")", &env);
        let first_rev = eval_int("(container-ctx-rev)", &env);
        let authoritative_ctx = eval_all("(container-ctx)", &env).unwrap();
        env.define(
            Rc::from("authoritative_room_msg"),
            Value::Msg(sample_term_msg(
                "did:ma:runtime#room",
                "did:ma:runtime#bag",
                Value::list(vec![Value::symbol(":child"), authoritative_ctx]),
            )),
        );

        eval_all(
            "((find-method :child) (list (container-ctx)) authoritative_room_msg)",
            &env,
        )
        .unwrap();

        assert_eq!(
            eval_int("(get-prop \"sent-count\")", &env),
            first_sent_count
        );
        assert_eq!(
            eval_int("(get-prop \"reply-count\")", &env),
            first_reply_count + 1
        );
        assert_eq!(eval_int("(container-ctx-rev)", &env), first_rev);
    }

    #[test]
    fn container_repeated_drop_repairs_stale_inventory_parent() {
        let env = container_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#bag".to_string());
        crate::state::set_config(config);

        eval_all(
            r#"
            (set-prop! "owner" "did:ma:did")
            (set-prop! "parent" "did:ma:runtime#room")
            (set-prop! "name" "bag")
            (set-prop! "nick" "Vadsekk")
            (set-prop! "description" "A sturdy canvas bag.")
            "#,
            &env,
        )
        .unwrap();
        let stale_ctx = eval_all(
            r#"(container-ctx-for-parent "did:ma:runtime#inventory")"#,
            &env,
        )
        .unwrap();
        env.define(Rc::from("stale_ctx"), stale_ctx);
        env.define(
            Rc::from("inventory_msg"),
            Value::Msg(sample_term_msg(
                "did:ma:runtime#inventory",
                "did:ma:runtime#bag",
                Value::symbol(":set-parent"),
            )),
        );

        eval_all(
            r#"
            ((find-method :set-parent)
             (list "did:ma:did" "did:ma:runtime#room" stale_ctx)
             inventory_msg)
            "#,
            &env,
        )
        .unwrap();

        assert_eq!(eval_int("(get-prop \"sent-count\")", &env), 2);
        assert_eq!(
            eval_str("(get-prop \"sent-target:1\")", &env),
            "did:ma:runtime#inventory"
        );
        assert_eq!(
            eval_str("(get-prop \"sent-target:2\")", &env),
            "did:ma:runtime#room"
        );
        assert_eq!(
            eval_all("(get-prop \"reply-term:1\")", &env).unwrap(),
            Value::list(vec![Value::symbol(":ok"), Value::str("drop requested")])
        );
    }

    #[test]
    fn thing_accepts_parent_ctx_from_target_parent_and_notifies_old_parent() {
        let env = thing_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#lamp".to_string());
        crate::state::set_config(config);

        eval_all(
            r#"
                        (set-prop! "parent" "did:ma:runtime#father")
                        (set-prop! "owner" "did:ma:owner")
                        "#,
            &env,
        )
        .unwrap();
        let parent_ctx = eval_all(
            r#"
                        (map-set
                            (map-set
                                (map-set
                                    (map-set
                                        (map-set
                                            (map-set
                                                (map-set (make-map) "actor" "did:ma:runtime#lamp")
                                                "kind" "thing")
                                            "protocol" "/ma/thing/0.0.1")
                                    "parent" "did:ma:runtime#mother")
                                "name" "lamp")
                                "nick" "new lamp")
                            "description" "Freshly transferred.")
                        "#,
            &env,
        )
        .unwrap();

        env.define(
            Rc::from("parent_msg"),
            Value::Msg(sample_term_msg(
                "did:ma:runtime#mother",
                "did:ma:runtime#lamp",
                Value::list(vec![Value::symbol(":child"), parent_ctx]),
            )),
        );
        eval_all("(set-node-pending-parent! \"did:ma:runtime#mother\")", &env).unwrap();
        eval_all("(on-message parent_msg)", &env).unwrap();

        assert_eq!(eval_str("(node-parent)", &env), "did:ma:runtime#mother");
        assert_eq!(eval_str("(nick)", &env), "new lamp");
        assert_eq!(
            eval_str("(get-prop \"sent-target:1\")", &env),
            "did:ma:runtime#father"
        );
        assert_eq!(
            eval_all("(car (get-prop \"sent-term:1\"))", &env).unwrap(),
            Value::symbol(":parent"),
        );
        assert_eq!(
            eval_str(
                "(ctx-text (car (cdr (get-prop \"sent-term:1\"))) \"parent\")",
                &env
            ),
            "did:ma:runtime#mother"
        );
        assert_eq!(
            eval_all("(get-prop \"reply-term:1\")", &env).unwrap(),
            Value::symbol(":ok"),
        );

        eval_all("(on-message parent_msg)", &env).unwrap();
        assert_eq!(eval_int("(get-prop \"sent-count\")", &env), 1);
        assert_eq!(eval_int("(get-prop \"reply-count\")", &env), 2);
    }

    #[test]
    fn agent_rejects_parent_ctx_from_non_parent() {
        let env = agent_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#agent".to_string());
        crate::state::set_config(config);

        eval_all(r#"(set-prop! "parent" "did:ma:runtime#father")"#, &env).unwrap();
        let parent_ctx = eval_all(
            r#"
                        (map-set
                            (map-set
                                (map-set
                                    (map-set
                                        (map-set
                                            (map-set
                                                (map-set (make-map) "actor" "did:ma:runtime#agent")
                                                "kind" "agent")
                                            "protocol" "/ma/scheme/agent/0.0.1")
                                        "parent" "did:ma:runtime#mother")
                                    "name" "Test Agent")
                                "nick" "agent")
                            "description" "A test agent.")
                        "#,
            &env,
        )
        .unwrap();

        env.define(
            Rc::from("forged_parent_msg"),
            Value::Msg(sample_term_msg(
                "did:ma:runtime#stranger",
                "did:ma:runtime#agent",
                Value::list(vec![Value::symbol(":child"), parent_ctx]),
            )),
        );
        eval_all("(on-message forged_parent_msg)", &env).unwrap();

        assert_eq!(eval_str("(node-parent)", &env), "did:ma:runtime#father");
        assert!(eval_bool("(not (has-prop? \"sent-count\"))", &env));
        assert_eq!(
            eval_all("(get-prop \"reply-term:1\")", &env).unwrap(),
            Value::list(vec![
                Value::symbol(":error"),
                Value::str("child ctx must name self and come from target parent"),
            ]),
        );
    }

    #[test]
    fn agent_accepts_parent_ctx_from_target_parent_and_notifies_old_parent() {
        let env = agent_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#agent".to_string());
        crate::state::set_config(config);

        eval_all(r#"(set-prop! "parent" "did:ma:runtime#father")"#, &env).unwrap();
        let parent_ctx = eval_all(
            r#"
                                                (map-set
                                                    (map-set
                                                        (map-set
                                                            (map-set
                                                                (map-set
                                                                    (map-set
                                                                        (map-set (make-map) "actor" "did:ma:runtime#agent")
                                                                        "kind" "agent")
                                                                    "protocol" "/ma/scheme/agent/0.0.1")
                                                                "parent" "did:ma:runtime#mother")
                                                            "name" "Test Agent")
                                                        "nick" "agent-on-tour")
                                                    "description" "Travelling under a new parent.")
                        "#,
            &env,
        )
        .unwrap();

        env.define(
            Rc::from("parent_msg"),
            Value::Msg(sample_term_msg(
                "did:ma:runtime#mother",
                "did:ma:runtime#agent",
                Value::list(vec![Value::symbol(":child"), parent_ctx]),
            )),
        );
        eval_all("(set-node-pending-parent! \"did:ma:runtime#mother\")", &env).unwrap();
        eval_all("(on-message parent_msg)", &env).unwrap();

        assert_eq!(eval_str("(node-parent)", &env), "did:ma:runtime#mother");
        assert_eq!(eval_str("(nick)", &env), "agent-on-tour");
        assert_eq!(
            eval_str("(get-prop \"sent-target:1\")", &env),
            "did:ma:runtime#father"
        );
        assert_eq!(
            eval_all("(car (get-prop \"sent-term:1\"))", &env).unwrap(),
            Value::symbol(":parent"),
        );
        assert_eq!(
            eval_all("(get-prop \"reply-term:1\")", &env).unwrap(),
            Value::symbol(":ok"),
        );

        eval_all("(on-message parent_msg)", &env).unwrap();
        assert_eq!(eval_int("(get-prop \"sent-count\")", &env), 1);
        assert_eq!(eval_int("(get-prop \"reply-count\")", &env), 2);
    }

    #[test]
    fn agent_treats_same_runtime_did_url_as_local_actor_caller() {
        let env = agent_env();
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        crate::state::set_config(config);
        env.define(
            Rc::from("msg"),
            Value::Msg(sample_msg("did:ma:runtime#room", "did:ma:runtime#agent")),
        );

        assert_eq!(
            eval_str(
                "(node-effective-did (list \"did:ma:did\" \"north\") msg)",
                &env
            ),
            "did:ma:did"
        );
        assert_eq!(
            eval_str(
                "(car (node-effective-args (list \"did:ma:did\" \"north\") msg))",
                &env
            ),
            "north"
        );
    }

    #[test]
    fn room_move_selects_an_available_exit() {
        let env = room_env();
        assert!(eval_bool("(not (random-exit-direction))", &env));
        remember_exit(&env, "did:ma:runtime#north-exit", "north");
        assert_eq!(eval_str("(random-exit-direction)", &env), "north");
    }

    #[test]
    fn room_exit_lookup_accepts_non_ascii_direction() {
        let env = room_env();
        remember_exit(&env, "did:ma:runtime#door-exit", "dør");

        assert_eq!(eval_str("(exits-text)", &env), "Exits: dør");
        assert_eq!(
            eval_str("(exit-target \"dør\")", &env),
            "did:ma:runtime#door-exit"
        );
    }

    #[test]
    fn room_exit_listing_is_direction_only() {
        let env = room_env();
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#room".to_string());
        crate::state::set_config(config);

        remember_exit(&env, "did:ma:runtime#north-exit", "north");

        assert_eq!(eval_str("(exits-text)", &env), "Exits: north");
        assert_eq!(
            eval_str("(exit-target \"north\")", &env),
            "did:ma:runtime#north-exit"
        );
    }

    #[test]
    fn room_exit_init_persists_exit_state() {
        let env = room_env();
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#source".to_string());
        crate::state::set_config(config);

        assert_eq!(
            eval_str(
                "(exit-init \"dør\" \"did:ma:runtime#source\" \"did:ma:runtime#kitchen\" \"\")",
                &env
            ),
            "(set-init-prop! \"endpoints\" (list \"did:ma:runtime#source\" \"did:ma:runtime#kitchen\"))\n(set-init-prop! \"parent\" \"did:ma:runtime#root\")\n(ma-save-state!)\n"
        );
    }

    #[test]
    fn room_exit_init_passes_owner_to_exit_actor() {
        let env = room_env();
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#source".to_string());
        crate::state::set_config(config);

        eval_all(
            r#"
            (set-prop! "owner" "did:ma:owner")
            "#,
            &env,
        )
        .unwrap();

        assert_eq!(
            eval_str(
                "(exit-init \"north\" \"did:ma:runtime#source\" \"did:ma:runtime#kitchen\" \"\")",
                &env
            ),
            "(set-init-prop! \"owner\" \"did:ma:owner\")\n(set-init-prop! \"endpoints\" (list \"did:ma:runtime#source\" \"did:ma:runtime#kitchen\"))\n(set-init-prop! \"parent\" \"did:ma:runtime#root\")\n(ma-save-state!)\n"
        );

        // A dug passage carries its minted lock key as `lock-secret`.
        assert_eq!(
            eval_str(
                "(exit-init \"north\" \"did:ma:runtime#source\" \"did:ma:runtime#kitchen\" \"424242\")",
                &env
            ),
            "(set-init-prop! \"owner\" \"did:ma:owner\")\n(set-init-prop! \"endpoints\" (list \"did:ma:runtime#source\" \"did:ma:runtime#kitchen\"))\n(set-init-prop! \"lock-secret\" \"424242\")\n(set-init-prop! \"parent\" \"did:ma:runtime#root\")\n(ma-save-state!)\n"
        );
    }

    #[test]
    fn room_exit_command_registers_exit() {
        let env = room_env();
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#room".to_string());
        crate::state::set_config(config);
        eval_all("(set-prop! \"owner\" \"did:ma:runtime#kitchen\")", &env).unwrap();

        // :exit registers a passage dug from the far side: a local name bound to
        // the exit's DID-URL in this room's exits map.
        env.define(
            Rc::from("msg"),
            Value::Msg(sample_term_msg(
                "did:ma:runtime#kitchen",
                "did:ma:runtime#room",
                Value::list(vec![
                    Value::symbol(":exit"),
                    Value::str("south"),
                    Value::str("did:ma:runtime#south-exit"),
                ]),
            )),
        );
        eval_all("(on-message msg)", &env).unwrap();
        assert_eq!(
            eval_str("(exit-target \"south\")", &env),
            "did:ma:runtime#south-exit"
        );

        // A non-DID argument is refused and leaves the map untouched.
        env.define(
            Rc::from("msg"),
            Value::Msg(sample_term_msg(
                "did:ma:runtime#kitchen",
                "did:ma:runtime#room",
                Value::list(vec![
                    Value::symbol(":exit"),
                    Value::str("south"),
                    Value::str("not-a-did"),
                ]),
            )),
        );
        eval_all("(on-message msg)", &env).unwrap();
        assert_eq!(
            eval_str("(exit-target \"south\")", &env),
            "did:ma:runtime#south-exit"
        );
    }

    #[test]
    fn passage_uses_house_for_a_direct_intent() {
        let env = exit_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#passage-x".to_string());
        crate::state::set_config(config);
        eval_all(
            r#"
            (set-prop! "endpoints" (list "did:ma:runtime#room-a" "did:ma:runtime#room-b"))
            (set-prop! "ctx" (make-map "runtime" "did:ma:runtime"
                                        "root" "did:ma:runtime#root"
                                        "entrance" "did:ma:runtime#concourse"
                                        "house" "did:ma:runtime#house"
                                        "rev" 1))
            "#,
            &env,
        )
        .unwrap();

        eval_all("(set! mock-signer \"did:ma:alice\")", &env).unwrap();
        env.define(
            Rc::from("intent"),
            eval_all(
                r#"
                (sign (make-map "intent" "traverse"
                                "did" "did:ma:alice"
                                "source" "did:ma:runtime#room-a"
                                "passage" "did:ma:runtime#passage-x"
                                "traverseId" "t1"
                                "issuedAt" 0
                                "expiresAt" 9999999999))
                "#,
                &env,
            )
            .unwrap(),
        );
        env.define(
            Rc::from("msg"),
            Value::Msg(sample_term_msg(
                "did:ma:alice",
                "did:ma:runtime#passage-x",
                Value::list(vec![
                    Value::symbol(":traverse"),
                    eval_all("intent", &env).unwrap(),
                ]),
            )),
        );
        eval_all("(on-message msg)", &env).unwrap();

        assert_eq!(
            eval_str("(get-prop \"sent-target:1\")", &env),
            "did:ma:runtime#house"
        );
        assert_eq!(
            eval_all("(car (get-prop \"sent-term:1\"))", &env).unwrap(),
            Value::symbol(":traverse-ctx")
        );

        eval_all("(set! mock-signer \"did:ma:runtime#house\")", &env).unwrap();
        env.define(
            Rc::from("user"),
            eval_all(
                r#"
                (sign (make-map "subject" "did:ma:alice"
                                "location" "did:ma:runtime#room-a"
                                "child" (make-map "actor" "did:ma:alice"
                                                  "parent" "did:ma:runtime#room-a"
                                                  "kind" "h00man"
                                                  "protocol" "/ma/agent/0.0.1")
                                "attributes" (make-map "mana" 200)
                                "checkedAt" 0
                                "expiresAt" 9999999999
                                "intent" intent))
                "#,
                &env,
            )
            .unwrap(),
        );
        eval_all("(set! mock-signer \"did:ma:runtime#passage-x\")", &env).unwrap();
        env.define(
            Rc::from("reply"),
            Value::Msg(sample_term_msg(
                "did:ma:runtime#house",
                "did:ma:runtime#passage-x",
                Value::list(vec![Value::symbol(":ok"), eval_all("user", &env).unwrap()]),
            )),
        );
        eval_all("(on-message reply)", &env).unwrap();

        assert_eq!(
            eval_str("(get-prop \"sent-target:2\")", &env),
            "did:ma:runtime#room-b"
        );
        assert_eq!(
            eval_all("(car (get-prop \"sent-term:2\"))", &env).unwrap(),
            Value::symbol(":enter")
        );
        assert!(eval_bool(
            "(equal? (record-state (record-ref \"did:ma:alice\")) \"pending\")",
            &env
        ));

        // Room B redirects to room C, and C's commit completes the traversal.
        eval_all(
            "(define approval (car (cdr (get-prop \"sent-term:2\"))))",
            &env,
        )
        .unwrap();
        eval_all("(set! mock-signer \"did:ma:runtime#room-b\")", &env).unwrap();
        env.define(
            Rc::from("redirect"),
            eval_all(
                r#"
                (sign (make-map "redirect" "traverse"
                                "approval" approval
                                "destination" "did:ma:runtime#room-c"
                                "checkedAt" 0
                                "expiresAt" 9999999999))
                "#,
                &env,
            )
            .unwrap(),
        );
        env.define(
            Rc::from("redirect-msg"),
            Value::Msg(sample_term_msg(
                "did:ma:runtime#room-b",
                "did:ma:runtime#passage-x",
                Value::list(vec![
                    Value::symbol(":redirect"),
                    eval_all("redirect", &env).unwrap(),
                ]),
            )),
        );
        eval_all("(on-message redirect-msg)", &env).unwrap();

        assert_eq!(
            eval_str("(get-prop \"sent-target:3\")", &env),
            "did:ma:runtime#room-c"
        );

        eval_all("(set! mock-signer \"did:ma:runtime#room-c\")", &env).unwrap();
        env.define(
            Rc::from("commit"),
            eval_all(
                r#"
                (sign (make-map "commit" "traverse"
                                "approval" approval
                                "redirect" redirect
                                "ctx" (make-map "actor" "did:ma:alice"
                                                 "parent" "did:ma:runtime#room-c"
                                                 "kind" "h00man"
                                                 "protocol" "/ma/agent/0.0.1"
                                                 "rev" 1)
                                "committedAt" 0))
                "#,
                &env,
            )
            .unwrap(),
        );
        env.define(
            Rc::from("commit-msg"),
            Value::Msg(sample_term_msg(
                "did:ma:runtime#room-c",
                "did:ma:runtime#passage-x",
                Value::list(vec![
                    Value::symbol(":ok"),
                    eval_all("commit", &env).unwrap(),
                ]),
            )),
        );
        eval_all("(on-message commit-msg)", &env).unwrap();

        assert_eq!(
            eval_str("(get-prop \"sent-target:4\")", &env),
            "did:ma:runtime#room-a"
        );
        assert_eq!(
            eval_all("(car (get-prop \"sent-term:4\"))", &env).unwrap(),
            Value::symbol(":leave")
        );
        assert_eq!(
            eval_str("(get-prop \"sent-target:5\")", &env),
            "did:ma:alice"
        );
        assert_eq!(
            eval_all("(car (get-prop \"sent-term:5\"))", &env).unwrap(),
            Value::symbol(":child")
        );
    }

    #[test]
    fn room_unregister_exit_clears_local_name() {
        let env = room_env();
        remember_exit(&env, "did:ma:runtime#north-exit", "north");
        eval_all("(unregister-exit! \"north\")", &env).unwrap();

        assert_eq!(eval_str("(exits-text)", &env), "Exits: none.");
        assert!(eval_bool("(not (exit-target \"north\"))", &env));
    }

    #[test]
    fn exit_fill_only_allows_owner_or_endpoint_to_end_it() {
        let env = exit_env();
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#north-exit".to_string());
        crate::state::set_config(config);
        eval_all(
            "(set-prop! \"endpoints\" (list \"did:ma:runtime#room\"))",
            &env,
        )
        .unwrap();

        // A bare :fill is not a signed fill request.
        env.define(
            Rc::from("msg"),
            Value::Msg(sample_term_msg(
                "did:ma:runtime#intruder",
                "did:ma:runtime#north-exit",
                Value::symbol(":fill"),
            )),
        );
        eval_all("(on-message msg)", &env).unwrap();
        assert!(eval_bool("(not (get-prop \"ended\"))", &env));

        // A request signed by another actor is refused.
        eval_all("(set! mock-signer \"did:ma:runtime#intruder\")", &env).unwrap();
        env.define(
            Rc::from("request"),
            eval_all(
                "(sign (make-map \"fill\" \"passage\" \"passage\" (self) \"requestedAt\" 0 \"expiresAt\" 9999999999))",
                &env,
            )
            .unwrap(),
        );
        env.define(
            Rc::from("msg"),
            Value::Msg(sample_term_msg(
                "did:ma:runtime#intruder",
                "did:ma:runtime#north-exit",
                Value::list(vec![
                    Value::symbol(":fill"),
                    eval_all("request", &env).unwrap(),
                ]),
            )),
        );
        eval_all("(on-message msg)", &env).unwrap();
        assert!(eval_bool("(not (get-prop \"ended\"))", &env));

        // A request signed by a known endpoint ends the passage.
        eval_all("(set! mock-signer \"did:ma:runtime#room\")", &env).unwrap();
        env.define(
            Rc::from("request"),
            eval_all(
                "(sign (make-map \"fill\" \"passage\" \"passage\" (self) \"requestedAt\" 0 \"expiresAt\" 9999999999))",
                &env,
            )
            .unwrap(),
        );
        env.define(
            Rc::from("msg"),
            Value::Msg(sample_term_msg(
                "did:ma:runtime#room",
                "did:ma:runtime#north-exit",
                Value::list(vec![
                    Value::symbol(":fill"),
                    eval_all("request", &env).unwrap(),
                ]),
            )),
        );
        eval_all("(on-message msg)", &env).unwrap();
        assert_eq!(eval_str("(get-prop \"ended\")", &env), "yes");
    }

    #[test]
    fn room_fill_broadcasts_typed_event() {
        let env = room_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#room".to_string());
        crate::state::set_config(config);
        eval_all(
            r#"
            (set-prop! "owner" "did:ma:owner")
            (test-did-presence! "did:ma:owner"
              (make-map "did" "did:ma:owner"
                        "parent" "did:ma:runtime#room"
                        "name" "Owner"
                        "nick" "Owner"
                        "description" "A visitor."
                        "rev" 1))
            (test-did-presence! "did:ma:observer"
              (make-map "did" "did:ma:observer"
                        "parent" "did:ma:runtime#room"
                        "name" "Observer"
                        "nick" "Observer"
                        "description" "A visitor."
                        "rev" 1))
            "#,
            &env,
        )
        .unwrap();
        remember_exit(&env, "did:ma:runtime#north-exit", "north");
        env.define(
            Rc::from("msg"),
            Value::Msg(sample_msg("did:ma:owner", "did:ma:runtime#room")),
        );

        eval_all("((find-method :fill) (list \"north\") msg)", &env).unwrap();

        assert_eq!(
            eval_str("(get-prop \"sent-target:1\")", &env),
            "did:ma:runtime#north-exit"
        );
        eval_all(
            r#"
            (define (fill-event-term index)
              (if (> index (get-prop "sent-count"))
                  #f
                  (let ((term (get-prop (string-append "sent-term:" (number->string index)))))
                    (if (and (pair? term)
                             (equal? (car term) :event)
                             (pair? (cdr term))
                             (equal? (car (cdr term)) :fill)
                             (pair? (cdr (cdr term)))
                             (map? (car (cdr (cdr term)))))
                        term
                        (fill-event-term (+ index 1))))))
            "#,
            &env,
        )
        .unwrap();
        assert!(eval_bool(
            "(let ((term (fill-event-term 1))) (and term (map? (car (cdr (cdr term))))))",
            &env
        ));
        assert_eq!(
            eval_str(
                "(ctx-text (car (cdr (cdr (fill-event-term 1)))) \"did\")",
                &env
            ),
            "did:ma:owner"
        );
        assert_eq!(
            eval_str("(car (cdr (cdr (cdr (fill-event-term 1)))))", &env),
            "north"
        );
    }

    #[test]
    fn room_accepts_a_fill_broadcast_only_from_the_named_passage() {
        let env = room_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#room".to_string());
        crate::state::set_config(config);
        eval_all("(set-prop! \"owner\" \"did:ma:owner\")", &env).unwrap();
        remember_exit(&env, "did:ma:runtime#north-exit", "north");

        eval_all("(set! mock-signer \"did:ma:owner\")", &env).unwrap();
        env.define(
            Rc::from("request"),
            eval_all(
                "(sign (make-map \"fill\" \"passage\" \"passage\" \"did:ma:runtime#north-exit\" \"requestedAt\" 0 \"expiresAt\" 9999999999))",
                &env,
            )
            .unwrap(),
        );

        // A broadcast signed by anyone but the named passage is ignored.
        eval_all("(set! mock-signer \"did:ma:runtime#intruder\")", &env).unwrap();
        env.define(
            Rc::from("forged"),
            eval_all(
                "(sign (make-map \"fill\" \"passage\" \"passage\" \"did:ma:runtime#north-exit\" \"request\" request))",
                &env,
            )
            .unwrap(),
        );
        env.define(
            Rc::from("msg"),
            Value::Msg(sample_term_msg(
                "did:ma:owner",
                "did:ma:runtime#room",
                Value::list(vec![
                    Value::symbol(":fill"),
                    eval_all("forged", &env).unwrap(),
                ]),
            )),
        );
        eval_all("(on-message msg)", &env).unwrap();
        assert_eq!(
            eval_str("(exit-target \"north\")", &env),
            "did:ma:runtime#north-exit"
        );

        // The passage's own broadcast removes every local name for it.
        eval_all("(set! mock-signer \"did:ma:runtime#north-exit\")", &env).unwrap();
        env.define(
            Rc::from("valid"),
            eval_all(
                "(sign (make-map \"fill\" \"passage\" \"passage\" \"did:ma:runtime#north-exit\" \"request\" request))",
                &env,
            )
            .unwrap(),
        );
        env.define(
            Rc::from("msg"),
            Value::Msg(sample_term_msg(
                "did:ma:owner",
                "did:ma:runtime#room",
                Value::list(vec![
                    Value::symbol(":fill"),
                    eval_all("valid", &env).unwrap(),
                ]),
            )),
        );
        eval_all("(on-message msg)", &env).unwrap();
        assert!(eval_bool("(not (exit-target \"north\"))", &env));
    }

    #[test]
    fn room_remembers_named_dig_target_for_idempotency() {
        let env = room_env();
        remember_exit(&env, "did:ma:runtime#door-exit", "dør");
        assert_eq!(
            eval_str("(remembered-new-room-target \"dør\")", &env),
            "did:ma:runtime#door-exit"
        );
        assert!(eval_bool(
            "(not (remembered-new-room-target \"stue\"))",
            &env
        ));
    }

    #[test]
    fn room_dig_links_only_full_did_urls() {
        let env = room_env();

        assert_eq!(
            eval_str(r#"(existing-room-target "did:ma:runtime#kitchen")"#, &env),
            "did:ma:runtime#kitchen"
        );
        assert_eq!(
            eval_str(r#"(existing-room-target "did:ma:runtime")"#, &env),
            "did:ma:runtime"
        );
        assert!(eval_bool(r#"(not (existing-room-target "bar"))"#, &env));
    }

    #[test]
    fn room_fragment_is_deterministic_by_direction() {
        let env = room_env();
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:k51runtime".to_string());
        config.insert("self".to_string(), "#source".to_string());
        crate::state::set_config(config);

        let door_frag = eval_str("(room-fragment \"dør\")", &env);
        assert!(door_frag.starts_with("room-"), "fragment was {door_frag}");
        assert_eq!(door_frag.len(), 21);
        assert!(door_frag[5..].chars().all(|c| c.is_ascii_hexdigit()));
        assert_eq!(door_frag, eval_str("(room-fragment \"dør\")", &env));
        assert_ne!(door_frag, eval_str("(room-fragment \"vindu\")", &env));

        let passage = eval_str("(passage-fragment \"dør\")", &env);
        assert!(passage.starts_with("passage-"), "fragment was {passage}");
        assert_eq!(passage.len(), 24);
        assert_eq!(passage, eval_str("(passage-fragment \"dør\")", &env));
        assert_ne!(passage, door_frag);
    }

    #[test]
    fn root_orphan_for_live_actor_forwards_owner_and_old_parent() {
        let env = root_actor_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#root".to_string());
        config.insert("root".to_string(), "did:ma:runtime#root".to_string());
        crate::state::set_config(config);
        eval_all(
            r#"
            (define (ma-entity-exists? actor)
              (equal? actor "did:ma:runtime#lamp"))
            "#,
            &env,
        )
        .unwrap();
        env.define(
            Rc::from("msg"),
            Value::Msg(sample_term_msg(
                "did:ma:owner",
                "did:ma:runtime#root",
                Value::list(vec![
                    Value::symbol(":orphan"),
                    Value::str("did:ma:runtime#lamp"),
                    Value::str("from"),
                    Value::str("did:ma:other#room"),
                ]),
            )),
        );

        eval_all("(on-message msg)", &env).unwrap();

        assert_eq!(
            eval_str("(get-prop \"sent-target:1\")", &env),
            "did:ma:runtime#lamp"
        );
        assert_eq!(
            eval_all("(get-prop \"sent-term:1\")", &env).unwrap(),
            Value::list(vec![
                Value::symbol(":orphan-root"),
                Value::str("did:ma:owner"),
                Value::str("did:ma:other#room"),
            ]),
        );
    }

    #[test]
    fn root_ctx_publishes_only_configured_full_service_did_urls() {
        let env = root_actor_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#root".to_string());
        config.insert("root".to_string(), "did:ma:runtime#root".to_string());
        config.insert(
            "scheduler".to_string(),
            "did:ma:runtime#scheduler".to_string(),
        );
        crate::state::set_config(config);
        eval_all("(set-prop! \"start\" \"did:ma:runtime#concourse\")", &env).unwrap();
        env.define(
            Rc::from("msg"),
            Value::Msg(sample_msg("did:ma:caller", "did:ma:runtime#root")),
        );

        eval_all("((find-method :ctx?) '() msg)", &env).unwrap();

        assert_eq!(
            eval_str(
                "(ctx-text (car (cdr (get-prop \"reply-term:1\"))) \"runtime\")",
                &env
            ),
            "did:ma:runtime"
        );
        assert_eq!(
            eval_str(
                "(ctx-text (car (cdr (get-prop \"reply-term:1\"))) \"root\")",
                &env
            ),
            "did:ma:runtime#root"
        );
        assert_eq!(
            eval_str(
                "(ctx-text (car (cdr (get-prop \"reply-term:1\"))) \"scheduler\")",
                &env
            ),
            "did:ma:runtime#scheduler"
        );
        assert_eq!(
            eval_str(
                "(ctx-text (car (cdr (get-prop \"reply-term:1\"))) \"entrance\")",
                &env
            ),
            "did:ma:runtime#concourse"
        );

        let mut fragment_config = std::collections::HashMap::new();
        fragment_config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        fragment_config.insert("self".to_string(), "did:ma:runtime#root".to_string());
        fragment_config.insert("root".to_string(), "did:ma:runtime#root".to_string());
        fragment_config.insert("scheduler".to_string(), "#scheduler".to_string());
        crate::state::set_config(fragment_config);

        eval_all("((find-method :ctx?) '() msg)", &env).unwrap();

        assert_eq!(
            eval_all("(car (get-prop \"reply-term:2\"))", &env).unwrap(),
            Value::symbol(":ok")
        );
        assert_eq!(
            eval_str(
                "(or (ctx-text (car (cdr (get-prop \"reply-term:2\"))) \"scheduler\") \"none\")",
                &env
            ),
            "none"
        );
    }

    #[test]
    fn root_enter_replies_with_configured_start_room() {
        let env = root_actor_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#root".to_string());
        crate::state::set_config(config);
        eval_all("(set-prop! \"start\" \"did:ma:runtime#concourse\")", &env).unwrap();
        env.define(
            Rc::from("msg"),
            Value::Msg(sample_msg("did:ma:caller", "did:ma:runtime#root")),
        );

        eval_all(
            "((find-method :enter) (list (make-map \"traverseId\" \"t1\")) msg)",
            &env,
        )
        .unwrap();

        assert_eq!(
            eval_all("(car (get-prop \"reply-term:1\"))", &env).unwrap(),
            Value::symbol(":entrance")
        );
        assert_eq!(
            eval_str("(car (cdr (get-prop \"reply-term:1\")))", &env),
            "did:ma:runtime#concourse"
        );
    }

    #[test]
    fn root_enter_denies_without_a_configured_start_room() {
        let env = root_actor_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#root".to_string());
        crate::state::set_config(config);
        env.define(
            Rc::from("msg"),
            Value::Msg(sample_msg("did:ma:caller", "did:ma:runtime#root")),
        );

        eval_all(
            "((find-method :enter) (list (make-map \"traverseId\" \"t1\")) msg)",
            &env,
        )
        .unwrap();

        assert_eq!(
            eval_all("(car (get-prop \"reply-term:1\"))", &env).unwrap(),
            Value::symbol(":deny")
        );
    }

    #[test]
    fn root_enter_treats_invalid_start_prop_as_unset() {
        let env = root_actor_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#root".to_string());
        crate::state::set_config(config);
        eval_all(r#"(set-prop! "start" "not-a-did-url")"#, &env).unwrap();
        env.define(
            Rc::from("msg"),
            Value::Msg(sample_msg("did:ma:caller", "did:ma:runtime#root")),
        );

        eval_all(
            "((find-method :enter) (list (make-map \"traverseId\" \"t1\")) msg)",
            &env,
        )
        .unwrap();

        assert_eq!(
            eval_all("(car (get-prop \"reply-term:1\"))", &env).unwrap(),
            Value::symbol(":deny")
        );
    }

    #[test]
    fn root_registers_local_full_actor_and_sends_its_runtime_ctx() {
        let env = root_actor_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#root".to_string());
        config.insert("root".to_string(), "did:ma:runtime#root".to_string());
        config.insert(
            "scheduler".to_string(),
            "did:ma:runtime#scheduler".to_string(),
        );
        crate::state::set_config(config);
        eval_all("(set-prop! \"start\" \"did:ma:runtime#concourse\")", &env).unwrap();
        env.define(
            Rc::from("msg"),
            Value::Msg(sample_msg("did:ma:runtime#lamp", "did:ma:runtime#root")),
        );

        eval_all("((find-method :register) '() msg)", &env).unwrap();

        assert_eq!(
            eval_str("(get-prop \"sent-target:1\")", &env),
            "did:ma:runtime#lamp"
        );
        assert_eq!(
            eval_all("(car (get-prop \"sent-term:1\"))", &env).unwrap(),
            Value::symbol(":ctx")
        );
        assert!(eval_bool(
            "(map-ref (get-prop \"subscribers\") \"did:ma:runtime#lamp\" #f)",
            &env
        ));
    }

    #[test]
    fn actor_accepts_runtime_ctx_only_from_its_full_root_did_url() {
        let env = runtime_ctx_actor_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#lamp".to_string());
        crate::state::set_config(config);
        eval_all(
            r#"
            (define runtime-ctx-test
              (map-set
                (map-set
                  (map-set
                    (map-set (make-map) "runtime" "did:ma:runtime")
                    "root" "did:ma:runtime#root")
                  "entrance" "did:ma:runtime#concourse")
                "rev" 1))
            "#,
            &env,
        )
        .unwrap();
        env.define(
            Rc::from("msg"),
            Value::Msg(sample_term_msg(
                "did:ma:runtime#root",
                "did:ma:runtime#lamp",
                Value::list(vec![
                    Value::symbol(":ctx"),
                    eval_all("runtime-ctx-test", &env).unwrap(),
                ]),
            )),
        );

        eval_all("(on-message msg)", &env).unwrap();
        assert_eq!(
            eval_all("(get-prop \"reply-term:1\")", &env).unwrap(),
            Value::symbol(":ok")
        );
        assert_eq!(
            eval_str("(ctx-text (get-prop \"ctx\") \"entrance\")", &env),
            "did:ma:runtime#concourse"
        );

        env.define(
            Rc::from("msg"),
            Value::Msg(sample_term_msg(
                "did:ma:other#root",
                "did:ma:runtime#lamp",
                Value::list(vec![
                    Value::symbol(":ctx"),
                    eval_all("runtime-ctx-test", &env).unwrap(),
                ]),
            )),
        );
        eval_all("(on-message msg)", &env).unwrap();

        assert_eq!(
            eval_all("(car (get-prop \"reply-term:2\"))", &env).unwrap(),
            Value::symbol(":error")
        );
    }

    #[test]
    fn root_orphan_for_unavailable_actor_sends_signed_repair_to_named_parent() {
        let env = root_actor_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#root".to_string());
        config.insert("root".to_string(), "did:ma:runtime#root".to_string());
        crate::state::set_config(config);
        eval_all("(define (ma-entity-exists? actor) #f)", &env).unwrap();
        env.define(
            Rc::from("msg"),
            Value::Msg(sample_term_msg(
                "did:ma:other#room",
                "did:ma:runtime#root",
                Value::list(vec![
                    Value::symbol(":orphan"),
                    Value::str("did:ma:runtime#lamp"),
                    Value::str("from"),
                    Value::str("did:ma:other#room"),
                ]),
            )),
        );

        eval_all("(on-message msg)", &env).unwrap();

        assert_eq!(
            eval_str("(get-prop \"sent-target:1\")", &env),
            "did:ma:other#room"
        );
        assert_eq!(
            eval_str(
                "(ctx-text (car (cdr (get-prop \"sent-term:1\"))) \"kind\")",
                &env
            ),
            "orphan"
        );
        assert_eq!(
            eval_str(
                "(ctx-text (car (cdr (get-prop \"sent-term:1\"))) \"parent\")",
                &env
            ),
            "did:ma:runtime#root"
        );
    }

    #[test]
    fn room_owner_can_evict_unreachable_orphan_child_idempotently() {
        let env = room_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#room".to_string());
        config.insert("root".to_string(), "did:ma:runtime#root".to_string());
        crate::state::set_config(config);
        eval_all(
            r#"
            (set-prop! "owner" "did:ma:owner")
            (test-agent-claim! "did:ma:other#orphan" "orphan")
            "#,
            &env,
        )
        .unwrap();
        env.define(
            Rc::from("msg"),
            Value::Msg(sample_term_msg(
                "did:ma:owner",
                "did:ma:runtime#room",
                Value::list(vec![
                    Value::symbol(":orphan"),
                    Value::str("did:ma:other#orphan"),
                ]),
            )),
        );

        eval_all("(on-message msg) (on-message msg)", &env).unwrap();

        assert!(eval_bool("(not (child-ctx \"did:ma:other#orphan\"))", &env));
        assert_eq!(
            eval_all("(get-prop \"reply-term:2\")", &env).unwrap(),
            Value::symbol(":ok")
        );
    }

    #[test]
    fn live_thing_accepts_root_orphan_adoption_only_for_its_owner() {
        let env = thing_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#lamp".to_string());
        config.insert("root".to_string(), "did:ma:runtime#root".to_string());
        crate::state::set_config(config);
        eval_all(
            r#"
                        (set-prop! "owner" "did:ma:owner")
                        (set-prop! "parent" "did:ma:other#room")
                        "#,
            &env,
        )
        .unwrap();
        env.define(
            Rc::from("owner_msg"),
            Value::Msg(sample_term_msg(
                "did:ma:runtime#root",
                "did:ma:runtime#lamp",
                Value::list(vec![
                    Value::symbol(":orphan-root"),
                    Value::str("did:ma:owner"),
                    Value::str("did:ma:other#room"),
                ]),
            )),
        );
        env.define(
            Rc::from("other_msg"),
            Value::Msg(sample_term_msg(
                "did:ma:runtime#root",
                "did:ma:runtime#lamp",
                Value::list(vec![
                    Value::symbol(":orphan-root"),
                    Value::str("did:ma:other"),
                    Value::str("did:ma:other#room"),
                ]),
            )),
        );

        eval_all("(set! parent-confirmed? #t)", &env).unwrap();
        eval_all("(on-message owner_msg)", &env).unwrap();
        assert_eq!(
            eval_str("(get-prop \"sent-target:1\")", &env),
            "did:ma:runtime#root"
        );
        assert_eq!(
            eval_str(
                "(ctx-text (car (cdr (get-prop \"sent-term:1\"))) \"parent\")",
                &env
            ),
            "did:ma:runtime#root"
        );

        eval_all("(on-message other_msg)", &env).unwrap();
        assert_eq!(
            eval_all("(get-prop \"reply-term:2\")", &env).unwrap(),
            Value::list(vec![
                Value::symbol(":error"),
                Value::str("only owner may orphan this actor")
            ]),
        );
    }

    #[test]
    fn root_orphans_lists_only_live_movable_children() {
        let env = root_actor_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#root".to_string());
        config.insert("root".to_string(), "did:ma:runtime#root".to_string());
        crate::state::set_config(config);
        eval_all(
                        r#"
                        (define (ma-entity-exists? actor)
                            (equal? actor "did:ma:runtime#lamp"))
                        (define (root-child actor kind protocol)
                            (map-set
                                (map-set
                                    (map-set
                                        (map-set
                                            (map-set
                                                (map-set
                                                    (map-set (make-map) "actor" actor)
                                                    "kind" kind)
                                                "protocol" protocol)
                                            "parent" (local-self))
                                        "name" actor)
                                    "nick" actor)
                                "description" actor))
                        (remember-child! (root-child "did:ma:runtime#lamp" "thing" "/ma/thing/0.0.1"))
                        (remember-child! (root-child "did:ma:runtime#room" "room" "/ma/room/0.0.1"))
                        (remember-child! (root-child "did:ma:runtime#dead" "container" "/ma/container/0.0.1"))
                        "#,
                        &env,
                )
                .unwrap();
        env.define(
            Rc::from("msg"),
            Value::Msg(sample_term_msg(
                "did:ma:anyone",
                "did:ma:runtime#root",
                Value::symbol(":orphans?"),
            )),
        );

        eval_all("(on-message msg)", &env).unwrap();

        assert_eq!(
            eval_all("(car (cdr (get-prop \"reply-term:1\")))", &env).unwrap(),
            Value::list(vec![
                eval_all("(child-ctx \"did:ma:runtime#lamp\")", &env).unwrap()
            ]),
        );
    }

    #[test]
    fn room_accepts_root_signed_repair_for_unavailable_movable_child() {
        let env = room_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#room".to_string());
        config.insert("root".to_string(), "did:ma:runtime#root".to_string());
        crate::state::set_config(config);
        eval_all(
            "(test-agent-claim! \"did:ma:other#orphan\" \"orphan\")",
            &env,
        )
        .unwrap();
        let repair = eval_all(
            r#"
                        (map-set
                            (map-set
                                (map-set
                                    (map-set
                                        (map-set
                                            (map-set
                                                (map-set (make-map) "actor" "did:ma:other#orphan")
                                                "kind" "orphan")
                                            "protocol" "/ma/orphan/0.0.1")
                                        "parent" "did:ma:other#root")
                                    "name" "orphan")
                                "nick" "orphan")
                            "description" "An unavailable orphaned actor.")
                        "#,
            &env,
        )
        .unwrap();
        env.define(
            Rc::from("msg"),
            Value::Msg(sample_term_msg(
                "did:ma:other#root",
                "did:ma:runtime#room",
                Value::list(vec![Value::symbol(":parent"), repair]),
            )),
        );

        eval_all("(on-message msg)", &env).unwrap();

        assert!(eval_bool("(not (child-ctx \"did:ma:other#orphan\"))", &env));
    }

    #[test]
    fn random_builtin_returns_integer_in_range() {
        let env = new_root_env();
        let value = eval_int("(random 3)", &env);
        assert!((0..3).contains(&value));
        assert!(eval_all("(random 0)", &env).is_err());
        assert!(eval_all("(random \"3\")", &env).is_err());
    }

    #[test]
    fn blake3_hashes_strings_as_lower_hex() {
        let env = new_root_env();

        assert_eq!(
            eval_str("(blake3 \"abc\")", &env),
            "6437b3ac38465133ffb63b75273a8db548c558465d79db03fd359c6cd5bd9d85"
        );
        assert_eq!(eval_str("(blake3 \"abc\" 8)", &env), "6437b3ac38465133");
        assert!(eval_all("(blake3 42)", &env).is_err());
        assert!(eval_all("(blake3 \"abc\" 0)", &env).is_err());
        assert!(eval_all("(blake3 \"abc\" 33)", &env).is_err());
    }

    #[test]
    fn arithmetic() {
        assert_eq!(run("(+ 1 2 3)"), Value::Int(6));
        assert_eq!(run("(- 10 3 2)"), Value::Int(5));
        assert_eq!(run("(* 2 3 4)"), Value::Int(24));
        assert_eq!(run("(/ 10 2)"), Value::Float(5.0));
    }

    #[test]
    fn integer_arithmetic_overflow_is_an_error() {
        let env = new_root_env();
        assert!(eval_all("(+ 9223372036854775807 1)", &env).is_err());
        assert!(eval_all("(- -9223372036854775808)", &env).is_err());
        assert!(eval_all("(* 9223372036854775807 2)", &env).is_err());
    }

    #[test]
    fn comparisons() {
        assert_eq!(run("(= 1 1 1)"), Value::Bool(true));
        assert_eq!(run("(< 1 2 3)"), Value::Bool(true));
        assert_eq!(run("(< 1 3 2)"), Value::Bool(false));
    }

    #[test]
    fn define_and_lookup() {
        assert_eq!(run("(define x 42) x"), Value::Int(42));
    }

    #[test]
    fn if_special_form() {
        assert_eq!(run("(if #t 1 2)"), Value::Int(1));
        assert_eq!(run("(if #f 1 2)"), Value::Int(2));
        assert_eq!(run("(if (= 1 2) 1)"), Value::Nil);
    }

    #[test]
    fn cond_special_form() {
        assert_eq!(
            run("(cond ((= 1 2) :no) ((= 1 1) :yes) (#t :fallback))"),
            Value::symbol(":yes")
        );
        assert_eq!(
            run("(cond ((= 1 2) :no) (else :fallback))"),
            Value::symbol(":fallback")
        );
        assert_eq!(run("(cond ((= 1 2) :no))"), Value::Nil);
    }

    #[test]
    fn cond_else_must_be_last() {
        let env = new_root_env();
        let err = eval_all("(cond (else :fallback) (#t :unreachable))", &env)
            .expect_err("non-final else clause should fail");
        assert_eq!(err.to_string(), "cond: else clause must be last");
    }

    #[test]
    fn when_and_unless() {
        assert_eq!(run("(when #t 1 2 3)"), Value::Int(3));
        assert_eq!(run("(when #f 1 2 3)"), Value::Nil);
        assert_eq!(run("(unless #f 1 2 3)"), Value::Int(3));
        assert_eq!(run("(unless #t 1 2 3)"), Value::Nil);
    }

    #[test]
    fn and_or() {
        assert_eq!(run("(and 1 2 3)"), Value::Int(3));
        assert_eq!(run("(and 1 #f 3)"), Value::Bool(false));
        assert_eq!(run("(or #f #f 3)"), Value::Int(3));
        assert_eq!(run("(or #f #f #f)"), Value::Bool(false));
    }

    #[test]
    fn lambda_and_application() {
        assert_eq!(run("((lambda (x y) (+ x y)) 3 4)"), Value::Int(7));
    }

    #[test]
    fn define_function_sugar() {
        assert_eq!(
            run("(define (square x) (* x x)) (square 5)"),
            Value::Int(25)
        );
    }

    #[test]
    fn let_forms() {
        assert_eq!(run("(let ((x 1) (y 2)) (+ x y))"), Value::Int(3));
        assert_eq!(run("(let* ((x 1) (y (+ x 1))) (+ x y))"), Value::Int(3));
        assert_eq!(
            run("(let loop ((n 3) (acc 0)) (if (= n 0) acc (loop (- n 1) (+ acc n))))"),
            Value::Int(6)
        );
        assert_eq!(
            run("(let loop ((f (lambda (x) x))) (procedure? f))"),
            Value::Bool(true)
        );
    }

    #[test]
    fn letrec_mutual_recursion() {
        let src = r#"
            (letrec ((even? (lambda (n) (if (= n 0) #t (odd? (- n 1)))))
                     (odd?  (lambda (n) (if (= n 0) #f (even? (- n 1))))))
              (even? 10))
        "#;
        assert_eq!(run(src), Value::Bool(true));
    }

    #[test]
    fn duplicate_bindings_are_rejected() {
        let env = new_root_env();
        assert!(eval_all("(lambda (x x) x)", &env).is_err());
        assert!(eval_all("(define (f x x) x)", &env).is_err());
        assert!(eval_all("(let ((x 1) (x 2)) x)", &env).is_err());
        assert!(eval_all("(let loop ((x 1) (x 2)) x)", &env).is_err());
        assert!(eval_all("(letrec ((x 1) (x 2)) x)", &env).is_err());
        assert_eq!(
            eval_all("(let* ((x 1) (x 2)) x)", &env).unwrap(),
            Value::Int(2)
        );
    }

    #[test]
    fn let_forms_require_a_body() {
        let env = new_root_env();
        assert!(eval_all("(let ((x 1)))", &env).is_err());
        assert!(eval_all("(let* ((x 1)))", &env).is_err());
        assert!(eval_all("(letrec ((x 1)))", &env).is_err());
    }

    #[test]
    fn set_bang_mutates_lexical_binding() {
        assert_eq!(run("(define x 1) (set! x (+ x 1)) x"), Value::Int(2));
    }

    #[test]
    fn quote_produces_inert_data() {
        assert_eq!(run("(car '(1 2 3))"), Value::Int(1));
    }

    #[test]
    fn malformed_special_forms_reject_extra_operands() {
        let env = new_root_env();
        assert!(eval_all("(quote a b)", &env).is_err());
        assert!(eval_all("(if #t 1 2 3)", &env).is_err());
        assert!(eval_all("(define x 1 2)", &env).is_err());
        assert!(eval_all("(define x)", &env).is_err());
        assert!(eval_all("(define x 1) (set! x 2 3)", &env).is_err());
    }

    #[test]
    fn deep_tail_recursion_does_not_overflow_stack() {
        // Required by ma-scheme-v1.md §7: self-tail-calls must run in O(1)
        // host stack. 1,000,000 iterations would blow a naively recursive
        // Rust implementation's stack; a trampoline handles it trivially.
        let src = r#"
            (define (count-down n)
              (if (= n 0) :done (count-down (- n 1))))
            (count-down 1000000)
        "#;
        assert_eq!(run(src), Value::symbol(":done"));
    }

    #[test]
    fn string_and_type_builtins() {
        assert_eq!(run(r#"(string-append "foo" "bar")"#), Value::str("foobar"));
        assert_eq!(run(r#"(string-length "føø")"#), Value::Int(3));
        assert_eq!(run(r#"(string-empty? "")"#), Value::Bool(true));
        assert_eq!(run(r##"(string-prefix? "#" "#room")"##), Value::Bool(true));
        assert_eq!(
            run(r##"(string-prefix? "#" "did:ma:abc#room")"##),
            Value::Bool(false)
        );
        assert_eq!(
            run(r#"(string-suffix? "room" "did:ma:abc#room")"#),
            Value::Bool(true)
        );
        assert_eq!(
            run(r##"(string-contains? "#" "did:ma:abc#room")"##),
            Value::Bool(true)
        );
        assert_eq!(run(r#"(substring "føøbar" 1 4)"#), Value::str("øøb"));
        assert_eq!(run(r#"(string-trim "  hi\n")"#), Value::str("hi"));
        assert_eq!(
            run(r#"(string-split "a,b,c" ",")"#),
            Value::list(vec![Value::str("a"), Value::str("b"), Value::str("c")])
        );
        assert_eq!(
            run(r#"(string-join (list "a" "b" "c") "/")"#),
            Value::str("a/b/c")
        );
        assert_eq!(run(r#"(string-upcase "abcæ")"#), Value::str("ABCÆ"));
        assert_eq!(run(r#"(string-downcase "ABCÆ")"#), Value::str("abcæ"));
        assert_eq!(run(r#"(char-upcase "æ")"#), Value::str("Æ"));
        assert_eq!(run(r#"(char-downcase "Æ")"#), Value::str("æ"));
        assert_eq!(run("(number->string 42)"), Value::str("42"));
        assert_eq!(run(r#"(string->number "42")"#), Value::Int(42));
        assert_eq!(run("(symbol->string ':Look)"), Value::str(":Look"));
        assert_eq!(run(r#"(string->symbol ":look")"#), Value::symbol(":look"));
        assert_eq!(run("(string? \"x\")"), Value::Bool(true));
        assert_eq!(run("(number? 1)"), Value::Bool(true));
        assert_eq!(run("(symbol? 'x)"), Value::Bool(true));
        assert_eq!(run("(map? (make-map))"), Value::Bool(true));
        assert_eq!(run("(procedure? car)"), Value::Bool(true));
    }

    #[test]
    fn cbor_roundtrip() {
        assert_eq!(
            run(r#"(cbor-decode (cbor-encode (make-map "a" 1 "b" "x")))"#),
            run(r#"(make-map "a" 1 "b" "x")"#)
        );
        assert_eq!(
            run(r#"(map-ref (cbor-decode (cbor-encode (make-map "n" (list 1 2 3)))) "n")"#),
            run("(list 1 2 3)")
        );
    }

    #[test]
    fn map_builtins() {
        assert_eq!(
            run(r#"(map-ref (make-map "a" 1 "b" 2) "a")"#),
            Value::Int(1)
        );
        assert_eq!(
            run(r#"(map-ref (make-map) "missing" "fallback")"#),
            Value::str("fallback")
        );
        assert_eq!(
            run(r#"(map-has-key? (make-map "a" 1) "a")"#),
            Value::Bool(true)
        );
        assert_eq!(
            run(r#"(map-keys (make-map "b" 2 "a" 1))"#),
            Value::list(vec![Value::str("a"), Value::str("b")])
        );
        assert_eq!(
            run(r#"(map-values (make-map "b" 2 "a" 1))"#),
            Value::list(vec![Value::Int(1), Value::Int(2)])
        );
        assert_eq!(
            run(r#"(map-ref (map-set (make-map "a" 1) "a" 9) "a")"#),
            Value::Int(9)
        );
        assert_eq!(
            run(r#"(map-has-key? (map-delete (make-map "a" 1) "a") "a")"#),
            Value::Bool(false)
        );
        assert_eq!(
            run(r#"(map-ref (alist->map (map->alist (make-map "a" 1))) "a")"#),
            Value::Int(1)
        );
        assert_eq!(
            run(r#"(map-ref (make-map "a" 1 "a" 2) "a")"#),
            Value::Int(2)
        );
    }

    #[test]
    fn equal_p_deep_comparison() {
        assert_eq!(run("(equal? '(1 2 3) '(1 2 3))"), Value::Bool(true));
        assert_eq!(run("(equal? '(1 2 3) '(1 2 4))"), Value::Bool(false));
    }

    // ── put/take protocol ──────────────────────────────────────────────────

    #[test]
    fn thing_put_by_parent_sends_put_request_to_root() {
        let env = thing_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#lamp".to_string());
        config.insert("root".to_string(), "did:ma:runtime#root".to_string());
        crate::state::set_config(config);
        env.define(
            Rc::from("msg"),
            Value::Msg(sample_term_msg(
                "did:ma:avatar",
                "did:ma:runtime#lamp",
                Value::list(vec![
                    Value::symbol(":put"),
                    Value::str("did:ma:runtime#bag"),
                ]),
            )),
        );

        eval_all(
            r#"
            (define (ma-random n) 42)
            (set-prop! "parent" "did:ma:avatar")
            (set-prop! "name" "lamp")
            (set-prop! "nick" "lamp")
            (set-prop! "description" "A lamp.")
            ((find-method :put) (list "did:ma:runtime#bag") msg)
            "#,
            &env,
        )
        .unwrap();

        // Sent :put-request to root.
        assert_eq!(
            eval_str("(get-prop \"sent-target:1\")", &env),
            "did:ma:runtime#root"
        );
        assert_eq!(
            eval_all("(car (get-prop \"sent-term:1\"))", &env).unwrap(),
            Value::symbol(":put-request")
        );
        let put_ctx_term = eval_all("(car (cdr (get-prop \"sent-term:1\")))", &env).unwrap();
        assert!(matches!(put_ctx_term, Value::Map(_)));
        assert_eq!(
            eval_all(
                "(map-ref (car (cdr (get-prop \"sent-term:1\"))) \"requestor\" \"\")",
                &env
            )
            .unwrap(),
            Value::str("did:ma:avatar")
        );
        assert_eq!(
            eval_all(
                "(map-ref (car (cdr (get-prop \"sent-term:1\"))) \"container\" \"\")",
                &env
            )
            .unwrap(),
            Value::str("did:ma:runtime#bag")
        );
        assert_eq!(
            eval_all(
                "(map-ref (car (cdr (get-prop \"sent-term:1\"))) \"item\" \"\")",
                &env
            )
            .unwrap(),
            Value::str("did:ma:runtime#lamp")
        );
        assert_eq!(
            eval_all("(car (get-prop \"reply-term:1\"))", &env).unwrap(),
            Value::symbol(":ok")
        );
    }

    #[test]
    fn thing_put_by_stranger_is_rejected() {
        let env = thing_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#lamp".to_string());
        crate::state::set_config(config);
        env.define(
            Rc::from("msg"),
            Value::Msg(sample_term_msg(
                "did:ma:stranger",
                "did:ma:runtime#lamp",
                Value::list(vec![
                    Value::symbol(":put"),
                    Value::str("did:ma:runtime#bag"),
                ]),
            )),
        );

        eval_all(
            r#"
            (define (ma-random n) 42)
            (set-prop! "owner" "did:ma:owner")
            (set-prop! "parent" "did:ma:avatar")
            ((find-method :put) (list "did:ma:runtime#bag") msg)
            "#,
            &env,
        )
        .unwrap();

        // No sends to root; error reply.
        assert!(eval_bool("(not (has-prop? \"sent-count\"))", &env));
        assert_eq!(
            eval_all("(car (get-prop \"reply-term:1\"))", &env).unwrap(),
            Value::symbol(":error")
        );
    }

    #[test]
    fn thing_put_from_root_drives_propose_parent_to_container() {
        let env = thing_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#lamp".to_string());
        config.insert("root".to_string(), "did:ma:runtime#root".to_string());
        crate::state::set_config(config);
        env.define(
            Rc::from("root_msg"),
            Value::Msg(sample_term_msg(
                "did:ma:runtime#root",
                "did:ma:runtime#lamp",
                Value::symbol(":put"),
            )),
        );

        eval_all(
            r#"
            (set-prop! "parent" "did:ma:avatar")
            (set-prop! "name" "lamp")
            (set-prop! "nick" "lamp")
            (set-prop! "description" "A lamp.")
            (define put-ctx (make-map "action" "put" "id" "test-id-1"
                                       "requestor" "did:ma:avatar"
                                       "item" "did:ma:runtime#lamp"
                                       "container" "did:ma:runtime#bag"))
            ((find-method :put) (list put-ctx) root_msg)
            "#,
            &env,
        )
        .unwrap();

        // propose-node-parent! sends :parent to container.
        assert_eq!(
            eval_str("(get-prop \"sent-target:1\")", &env),
            "did:ma:runtime#bag"
        );
        assert_eq!(
            eval_all("(car (get-prop \"sent-term:1\"))", &env).unwrap(),
            Value::symbol(":parent")
        );
    }

    #[test]
    fn thing_take_from_root_drives_propose_hold_to_requestor() {
        let env = thing_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#lamp".to_string());
        config.insert("root".to_string(), "did:ma:runtime#root".to_string());
        crate::state::set_config(config);
        env.define(
            Rc::from("root_msg"),
            Value::Msg(sample_term_msg(
                "did:ma:runtime#root",
                "did:ma:runtime#lamp",
                Value::symbol(":take"),
            )),
        );

        eval_all(
            r#"
            (set-prop! "parent" "did:ma:runtime#bag")
            (set-prop! "name" "lamp")
            (set-prop! "nick" "lamp")
            (set-prop! "description" "A lamp.")
            (define take-ctx (make-map "action" "take" "id" "test-id-2"
                                        "requestor" "did:ma:avatar"
                                        "item" "did:ma:runtime#lamp"
                                        "container" "did:ma:runtime#bag"))
            ((find-method :take) (list take-ctx) root_msg)
            "#,
            &env,
        )
        .unwrap();

        // propose-node-hold! sends :parent to bare DID requestor.
        assert_eq!(
            eval_str("(get-prop \"sent-target:1\")", &env),
            "did:ma:avatar"
        );
        assert_eq!(
            eval_all("(car (get-prop \"sent-term:1\"))", &env).unwrap(),
            Value::symbol(":parent")
        );
    }

    #[test]
    fn thing_take_accepts_cross_runtime_relay_from_parents_root() {
        // Item is hosted by did:ma:old, co-located in did:ma:new, parented by
        // did:ma:new#bag. The containing container's runtime root
        // (did:ma:new#root) relays :take; the item must accept it even though
        // its own host root is did:ma:old#root.
        let env = thing_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:old".to_string());
        config.insert("self".to_string(), "did:ma:old#lamp".to_string());
        config.insert("root".to_string(), "did:ma:old#root".to_string());
        crate::state::set_config(config);
        env.define(
            Rc::from("relay_msg"),
            Value::Msg(sample_term_msg(
                "did:ma:new#root",
                "did:ma:old#lamp",
                Value::symbol(":take"),
            )),
        );

        eval_all(
            r#"
            (set-prop! "here" "did:ma:new#concourse")
            (set-prop! "parent" "did:ma:new#bag")
            (set-prop! "name" "lamp")
            (set-prop! "nick" "lamp")
            (set-prop! "description" "A lamp.")
            (define take-ctx (make-map "action" "take" "id" "test-x"
                                        "requestor" "did:ma:avatar"
                                        "item" "did:ma:old#lamp"
                                        "container" "did:ma:new#bag"))
            ((find-method :take) (list take-ctx) relay_msg)
            "#,
            &env,
        )
        .unwrap();

        assert_eq!(
            eval_str("(get-prop \"sent-target:1\")", &env),
            "did:ma:avatar"
        );
        assert_eq!(
            eval_all("(car (get-prop \"sent-term:1\"))", &env).unwrap(),
            Value::symbol(":parent")
        );
    }

    #[test]
    fn thing_take_ignores_cross_runtime_relay_when_container_is_not_parent() {
        // A foreign runtime's root relays a :take whose container is not our
        // current parent — must be ignored, not handed to the requestor.
        let env = thing_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:old".to_string());
        config.insert("self".to_string(), "did:ma:old#lamp".to_string());
        config.insert("root".to_string(), "did:ma:old#root".to_string());
        crate::state::set_config(config);
        env.define(
            Rc::from("relay_msg"),
            Value::Msg(sample_term_msg(
                "did:ma:evil#root",
                "did:ma:old#lamp",
                Value::symbol(":take"),
            )),
        );

        eval_all(
            r#"
            (set-prop! "parent" "did:ma:new#bag")
            (set-prop! "name" "lamp")
            (set-prop! "nick" "lamp")
            (set-prop! "description" "A lamp.")
            (define take-ctx (make-map "action" "take" "id" "test-y"
                                        "requestor" "did:ma:attacker"
                                        "item" "did:ma:old#lamp"
                                        "container" "did:ma:evil#bag"))
            ((find-method :take) (list take-ctx) relay_msg)
            "#,
            &env,
        )
        .unwrap();

        assert!(eval_bool("(not (has-prop? \"sent-count\"))", &env));
    }

    #[test]
    fn thing_take_from_non_root_is_ignored() {
        let env = thing_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#lamp".to_string());
        crate::state::set_config(config);
        env.define(
            Rc::from("msg"),
            Value::Msg(sample_term_msg(
                "did:ma:stranger",
                "did:ma:runtime#lamp",
                Value::symbol(":take"),
            )),
        );

        eval_all(
            r#"
            (define take-ctx (make-map "action" "take" "id" "t1"
                                        "requestor" "did:ma:stranger"
                                        "item" "did:ma:runtime#lamp"
                                        "container" "did:ma:runtime#bag"))
            ((find-method :take) (list take-ctx) msg)
            "#,
            &env,
        )
        .unwrap();

        assert!(eval_bool("(not (has-prop? \"sent-count\"))", &env));
        assert!(eval_bool("(not (has-prop? \"reply-count\"))", &env));
    }

    #[test]
    fn container_put_from_root_refuses_and_notifies_if_locked() {
        let env = container_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#bag".to_string());
        config.insert("root".to_string(), "did:ma:runtime#root".to_string());
        crate::state::set_config(config);
        env.define(
            Rc::from("root_msg"),
            Value::Msg(sample_term_msg(
                "did:ma:runtime#root",
                "did:ma:runtime#bag",
                Value::symbol(":put"),
            )),
        );

        eval_all(
            r#"
            (set-prop! "locked" "true")
            (set-prop! "locked-message" "The bag is locked.")
            (define put-ctx (make-map "action" "put" "id" "p1"
                                       "requestor" "did:ma:avatar"
                                       "item" "did:ma:runtime#lamp"
                                       "container" "did:ma:runtime#bag"))
            ((find-method :put) (list put-ctx) root_msg)
            "#,
            &env,
        )
        .unwrap();

        // Sends :put-event failed to requestor.
        assert_eq!(
            eval_str("(get-prop \"sent-target:1\")", &env),
            "did:ma:avatar"
        );
        assert_eq!(
            eval_all("(car (get-prop \"sent-term:1\"))", &env).unwrap(),
            Value::symbol(":put-event")
        );
        assert_eq!(
            eval_all(
                "(map-ref (car (cdr (get-prop \"sent-term:1\"))) \"status\" \"\")",
                &env
            )
            .unwrap(),
            Value::str("failed")
        );
    }

    #[test]
    fn container_put_from_root_refuses_and_notifies_if_closed() {
        let env = container_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#bag".to_string());
        config.insert("root".to_string(), "did:ma:runtime#root".to_string());
        crate::state::set_config(config);
        env.define(
            Rc::from("root_msg"),
            Value::Msg(sample_term_msg(
                "did:ma:runtime#root",
                "did:ma:runtime#bag",
                Value::symbol(":put"),
            )),
        );

        eval_all(
            r#"
            (set-prop! "closed" "true")
            (define put-ctx (make-map "action" "put" "id" "p1"
                                       "requestor" "did:ma:avatar"
                                       "item" "did:ma:runtime#lamp"
                                       "container" "did:ma:runtime#bag"))
            ((find-method :put) (list put-ctx) root_msg)
            "#,
            &env,
        )
        .unwrap();

        // Sends :put-event failed to requestor.
        assert_eq!(
            eval_str("(get-prop \"sent-target:1\")", &env),
            "did:ma:avatar"
        );
        assert_eq!(
            eval_all("(car (get-prop \"sent-term:1\"))", &env).unwrap(),
            Value::symbol(":put-event")
        );
        assert_eq!(
            eval_all(
                "(map-ref (car (cdr (get-prop \"sent-term:1\"))) \"status\" \"\")",
                &env
            )
            .unwrap(),
            Value::str("failed")
        );
    }

    #[test]
    fn container_put_from_root_refuses_and_notifies_if_full() {
        let env = container_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#bag".to_string());
        config.insert("root".to_string(), "did:ma:runtime#root".to_string());
        crate::state::set_config(config);
        env.define(
            Rc::from("root_msg"),
            Value::Msg(sample_term_msg(
                "did:ma:runtime#root",
                "did:ma:runtime#bag",
                Value::symbol(":put"),
            )),
        );

        eval_all(
            r#"
            (set-prop! "max-children" "0")
            (define put-ctx (make-map "action" "put" "id" "p2"
                                       "requestor" "did:ma:avatar"
                                       "item" "did:ma:runtime#lamp"
                                       "container" "did:ma:runtime#bag"))
            ((find-method :put) (list put-ctx) root_msg)
            "#,
            &env,
        )
        .unwrap();

        assert_eq!(
            eval_str("(get-prop \"sent-target:1\")", &env),
            "did:ma:avatar"
        );
        assert_eq!(
            eval_all(
                "(map-ref (car (cdr (get-prop \"sent-term:1\"))) \"status\" \"\")",
                &env
            )
            .unwrap(),
            Value::str("failed")
        );
        assert_eq!(
            eval_all(
                "(map-ref (car (cdr (get-prop \"sent-term:1\"))) \"reason\" \"\")",
                &env
            )
            .unwrap(),
            Value::str("container is full")
        );
    }

    #[test]
    fn container_put_from_root_silent_when_open_and_not_full() {
        let env = container_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#bag".to_string());
        config.insert("root".to_string(), "did:ma:runtime#root".to_string());
        crate::state::set_config(config);
        env.define(
            Rc::from("root_msg"),
            Value::Msg(sample_term_msg(
                "did:ma:runtime#root",
                "did:ma:runtime#bag",
                Value::symbol(":put"),
            )),
        );

        eval_all(
            r#"
            (define put-ctx (make-map "action" "put" "id" "p3"
                                       "requestor" "did:ma:avatar"
                                       "item" "did:ma:runtime#lamp"
                                       "container" "did:ma:runtime#bag"))
            ((find-method :put) (list put-ctx) root_msg)
            "#,
            &env,
        )
        .unwrap();

        // Does nothing (no sends) — item's :parent will arrive when item calls propose-node-parent!
        assert!(eval_bool("(not (has-prop? \"sent-count\"))", &env));
    }

    #[test]
    fn container_put_by_parent_sends_put_request_to_root() {
        let env = container_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#bag".to_string());
        config.insert("root".to_string(), "did:ma:runtime#root".to_string());
        crate::state::set_config(config);
        env.define(
            Rc::from("msg"),
            Value::Msg(sample_term_msg(
                "did:ma:avatar",
                "did:ma:runtime#bag",
                Value::list(vec![
                    Value::symbol(":put"),
                    Value::str("did:ma:runtime#vault"),
                ]),
            )),
        );

        eval_all(
            r#"
            (define (ma-random n) 42)
            (set-prop! "parent" "did:ma:avatar")
            (set-prop! "name" "bag")
            (set-prop! "nick" "bag")
            (set-prop! "description" "A bag.")
            ((find-method :put) (list "did:ma:runtime#vault") msg)
            "#,
            &env,
        )
        .unwrap();

        // Sends :put-request to root.
        assert_eq!(
            eval_str("(get-prop \"sent-target:1\")", &env),
            "did:ma:runtime#root"
        );
        assert_eq!(
            eval_all("(car (get-prop \"sent-term:1\"))", &env).unwrap(),
            Value::symbol(":put-request")
        );
        let put_ctx = eval_all("(car (cdr (get-prop \"sent-term:1\")))", &env).unwrap();
        assert!(matches!(put_ctx, Value::Map(_)));
        assert_eq!(
            eval_all(
                "(map-ref (car (cdr (get-prop \"sent-term:1\"))) \"requestor\" \"\")",
                &env
            )
            .unwrap(),
            Value::str("did:ma:avatar")
        );
        assert_eq!(
            eval_all(
                "(map-ref (car (cdr (get-prop \"sent-term:1\"))) \"container\" \"\")",
                &env
            )
            .unwrap(),
            Value::str("did:ma:runtime#vault")
        );
        assert_eq!(
            eval_all(
                "(map-ref (car (cdr (get-prop \"sent-term:1\"))) \"item\" \"\")",
                &env
            )
            .unwrap(),
            Value::str("did:ma:runtime#bag")
        );
        assert_eq!(
            eval_all("(car (get-prop \"reply-term:1\"))", &env).unwrap(),
            Value::symbol(":ok")
        );
    }

    #[test]
    fn container_put_by_stranger_is_rejected() {
        let env = container_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#bag".to_string());
        crate::state::set_config(config);
        env.define(
            Rc::from("msg"),
            Value::Msg(sample_term_msg(
                "did:ma:stranger",
                "did:ma:runtime#bag",
                Value::list(vec![
                    Value::symbol(":put"),
                    Value::str("did:ma:runtime#vault"),
                ]),
            )),
        );

        eval_all(
            r#"
            (set-prop! "owner" "did:ma:owner")
            (set-prop! "parent" "did:ma:avatar")
            ((find-method :put) (list "did:ma:runtime#vault") msg)
            "#,
            &env,
        )
        .unwrap();

        // No sends to root; error reply.
        assert!(eval_bool("(not (has-prop? \"sent-count\"))", &env));
        assert_eq!(
            eval_all("(car (get-prop \"reply-term:1\"))", &env).unwrap(),
            Value::symbol(":error")
        );
    }

    #[test]
    fn container_put_from_root_as_item_drives_propose_parent() {
        let env = container_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#bag".to_string());
        config.insert("root".to_string(), "did:ma:runtime#root".to_string());
        crate::state::set_config(config);
        env.define(
            Rc::from("root_msg"),
            Value::Msg(sample_term_msg(
                "did:ma:runtime#root",
                "did:ma:runtime#bag",
                Value::symbol(":put"),
            )),
        );

        eval_all(
            r#"
            (set-prop! "parent" "did:ma:avatar")
            (set-prop! "name" "bag")
            (set-prop! "nick" "bag")
            (set-prop! "description" "A bag.")
            (define put-ctx (make-map "action" "put" "id" "test-id-1"
                                       "requestor" "did:ma:avatar"
                                       "item" "did:ma:runtime#bag"
                                       "container" "did:ma:runtime#vault"))
            ((find-method :put) (list put-ctx) root_msg)
            "#,
            &env,
        )
        .unwrap();

        // propose-node-parent! sends :parent to target container.
        assert_eq!(
            eval_str("(get-prop \"sent-target:1\")", &env),
            "did:ma:runtime#vault"
        );
        assert_eq!(
            eval_all("(car (get-prop \"sent-term:1\"))", &env).unwrap(),
            Value::symbol(":parent")
        );
        // reply-ok sends the bare :ok atom (not a list), so compare directly.
        assert_eq!(
            eval_all("(get-prop \"reply-term:1\")", &env).unwrap(),
            Value::symbol(":ok")
        );
    }

    #[test]
    fn container_take_forwards_take_request_to_root_when_item_present() {
        let env = container_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#bag".to_string());
        config.insert("root".to_string(), "did:ma:runtime#root".to_string());
        crate::state::set_config(config);
        env.define(
            Rc::from("msg"),
            Value::Msg(sample_term_msg(
                "did:ma:avatar",
                "did:ma:runtime#bag",
                Value::list(vec![
                    Value::symbol(":take"),
                    Value::str("did:ma:runtime#lamp"),
                ]),
            )),
        );

        eval_all(
            r#"
            (define (ma-random n) 42)
            (remember-child! (make-map "actor" "did:ma:runtime#lamp"
                                        "kind" "thing"
                                        "protocol" "/ma/thing/0.0.1"
                                        "parent" "did:ma:runtime#bag"
                                        "name" "lamp"
                                        "nick" "lamp"
                                        "description" "A lamp."))
            ((find-method :take) (list "did:ma:runtime#lamp") msg)
            "#,
            &env,
        )
        .unwrap();

        assert_eq!(
            eval_str("(get-prop \"sent-target:1\")", &env),
            "did:ma:runtime#root"
        );
        assert_eq!(
            eval_all("(car (get-prop \"sent-term:1\"))", &env).unwrap(),
            Value::symbol(":take-request")
        );
        assert_eq!(
            eval_all(
                "(map-ref (car (cdr (get-prop \"sent-term:1\"))) \"requestor\" \"\")",
                &env
            )
            .unwrap(),
            Value::str("did:ma:avatar")
        );
        assert_eq!(
            eval_all(
                "(map-ref (car (cdr (get-prop \"sent-term:1\"))) \"item\" \"\")",
                &env
            )
            .unwrap(),
            Value::str("did:ma:runtime#lamp")
        );
        assert_eq!(
            eval_all("(car (get-prop \"reply-term:1\"))", &env).unwrap(),
            Value::symbol(":ok")
        );
    }

    #[test]
    fn container_take_from_root_drives_propose_hold_to_requestor() {
        let env = container_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#bag".to_string());
        config.insert("root".to_string(), "did:ma:runtime#root".to_string());
        crate::state::set_config(config);
        env.define(
            Rc::from("root_msg"),
            Value::Msg(sample_term_msg(
                "did:ma:runtime#root",
                "did:ma:runtime#bag",
                Value::symbol(":take"),
            )),
        );

        eval_all(
            r#"
            (set-prop! "parent" "did:ma:runtime#room")
            (set-prop! "name" "bag")
            (set-prop! "nick" "bag")
            (set-prop! "description" "A bag.")
            (define take-ctx (make-map "action" "take" "id" "test-id-3"
                                        "requestor" "did:ma:avatar"
                                        "item" "did:ma:runtime#bag"
                                        "container" "did:ma:runtime#room"))
            ((find-method :take) (list take-ctx) root_msg)
            "#,
            &env,
        )
        .unwrap();

        // propose-node-hold! sends :parent to bare DID requestor.
        assert_eq!(
            eval_str("(get-prop \"sent-target:1\")", &env),
            "did:ma:avatar"
        );
        assert_eq!(
            eval_all("(car (get-prop \"sent-term:1\"))", &env).unwrap(),
            Value::symbol(":parent")
        );
    }

    #[test]
    fn container_take_refuses_if_locked() {
        let env = container_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#bag".to_string());
        crate::state::set_config(config);
        env.define(
            Rc::from("msg"),
            Value::Msg(sample_term_msg(
                "did:ma:avatar",
                "did:ma:runtime#bag",
                Value::list(vec![
                    Value::symbol(":take"),
                    Value::str("did:ma:runtime#lamp"),
                ]),
            )),
        );

        eval_all(
            r#"
            (set-prop! "locked" "true")
            ((find-method :take) (list "did:ma:runtime#lamp") msg)
            "#,
            &env,
        )
        .unwrap();

        assert!(eval_bool("(not (has-prop? \"sent-count\"))", &env));
        assert_eq!(
            eval_all("(car (get-prop \"reply-term:1\"))", &env).unwrap(),
            Value::symbol(":error")
        );
    }

    #[test]
    fn container_take_refuses_if_closed() {
        let env = container_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#bag".to_string());
        crate::state::set_config(config);
        env.define(
            Rc::from("msg"),
            Value::Msg(sample_term_msg(
                "did:ma:avatar",
                "did:ma:runtime#bag",
                Value::list(vec![
                    Value::symbol(":take"),
                    Value::str("did:ma:runtime#lamp"),
                ]),
            )),
        );

        eval_all(
            r#"
            (set-prop! "closed" "true")
            ((find-method :take) (list "did:ma:runtime#lamp") msg)
            "#,
            &env,
        )
        .unwrap();

        assert!(eval_bool("(not (has-prop? \"sent-count\"))", &env));
        assert_eq!(
            eval_all("(car (get-prop \"reply-term:1\"))", &env).unwrap(),
            Value::symbol(":error")
        );
    }

    #[test]
    fn container_take_refuses_if_item_not_in_children() {
        let env = container_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#bag".to_string());
        crate::state::set_config(config);
        env.define(
            Rc::from("msg"),
            Value::Msg(sample_term_msg(
                "did:ma:avatar",
                "did:ma:runtime#bag",
                Value::list(vec![
                    Value::symbol(":take"),
                    Value::str("did:ma:runtime#lamp"),
                ]),
            )),
        );

        eval_all(
            "((find-method :take) (list \"did:ma:runtime#lamp\") msg)",
            &env,
        )
        .unwrap();

        assert!(eval_bool("(not (has-prop? \"sent-count\"))", &env));
        assert_eq!(
            eval_all("(car (get-prop \"reply-term:1\"))", &env).unwrap(),
            Value::symbol(":error")
        );
    }

    #[test]
    fn root_put_request_relays_without_spatial_check() {
        // Root no longer keeps an actor registry or checks co-location itself
        // (removed — replaced by container.ma's own "here"-based admission
        // check via the ordinary ctx-passing protocol). Root is a pure relay.
        let env = root_actor_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#root".to_string());
        crate::state::set_config(config);
        eval_all(
            r#"
            (define put-ctx (make-map "action" "put" "id" "put-1"
                                       "requestor" "did:ma:avatar"
                                       "item" "did:ma:runtime#lamp"
                                       "container" "did:ma:runtime#bag"))
            "#,
            &env,
        )
        .unwrap();
        env.define(
            Rc::from("msg"),
            Value::Msg(sample_term_msg(
                "did:ma:runtime#lamp",
                "did:ma:runtime#root",
                Value::symbol(":put-request"),
            )),
        );

        eval_all("((find-method :put-request) (list put-ctx) msg)", &env).unwrap();

        // send 1: :put-event ok to requestor
        assert_eq!(
            eval_str("(get-prop \"sent-target:1\")", &env),
            "did:ma:avatar"
        );
        assert_eq!(
            eval_all("(car (get-prop \"sent-term:1\"))", &env).unwrap(),
            Value::symbol(":put-event")
        );
        assert_eq!(
            eval_all(
                "(map-ref (car (cdr (get-prop \"sent-term:1\"))) \"status\" \"\")",
                &env
            )
            .unwrap(),
            Value::str("ok")
        );
        // send 2: :put to container
        assert_eq!(
            eval_str("(get-prop \"sent-target:2\")", &env),
            "did:ma:runtime#bag"
        );
        assert_eq!(
            eval_all("(car (get-prop \"sent-term:2\"))", &env).unwrap(),
            Value::symbol(":put")
        );
        // send 3: :put to item
        assert_eq!(
            eval_str("(get-prop \"sent-target:3\")", &env),
            "did:ma:runtime#lamp"
        );
        assert_eq!(
            eval_all("(car (get-prop \"sent-term:3\"))", &env).unwrap(),
            Value::symbol(":put")
        );
        // reply with id
        assert_eq!(
            eval_all("(get-prop \"reply-term:1\")", &env).unwrap(),
            Value::list(vec![Value::symbol(":ok"), Value::str("put-1")])
        );
    }

    #[test]
    fn root_take_request_relays_without_spatial_check() {
        // Same simplification as put-request: root just relays.
        let env = root_actor_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#root".to_string());
        crate::state::set_config(config);
        eval_all(
            r#"
            (define take-ctx (make-map "action" "take" "id" "take-1"
                                        "requestor" "did:ma:avatar"
                                        "item" "did:ma:runtime#lamp"
                                        "container" "did:ma:runtime#bag"))
            "#,
            &env,
        )
        .unwrap();
        env.define(
            Rc::from("msg"),
            Value::Msg(sample_term_msg(
                "did:ma:runtime#bag",
                "did:ma:runtime#root",
                Value::symbol(":take-request"),
            )),
        );

        eval_all("((find-method :take-request) (list take-ctx) msg)", &env).unwrap();

        // send 1: :take-event ok to requestor
        assert_eq!(
            eval_str("(get-prop \"sent-target:1\")", &env),
            "did:ma:avatar"
        );
        assert_eq!(
            eval_all("(car (get-prop \"sent-term:1\"))", &env).unwrap(),
            Value::symbol(":take-event")
        );
        assert_eq!(
            eval_all(
                "(map-ref (car (cdr (get-prop \"sent-term:1\"))) \"status\" \"\")",
                &env
            )
            .unwrap(),
            Value::str("ok")
        );
        // send 2: :take to item
        assert_eq!(
            eval_str("(get-prop \"sent-target:2\")", &env),
            "did:ma:runtime#lamp"
        );
        assert_eq!(
            eval_all("(car (get-prop \"sent-term:2\"))", &env).unwrap(),
            Value::symbol(":take")
        );
        assert_eq!(
            eval_all("(get-prop \"reply-term:1\")", &env).unwrap(),
            Value::list(vec![Value::symbol(":ok"), Value::str("take-1")])
        );
    }

    #[test]
    fn container_forgets_child_when_child_announces_bare_did_parent() {
        // Regression: when a thing is taken into an avatar inventory its new parent
        // is a bare DID. The old container must still forget it.
        let env = container_env();
        install_send_reply_recorders(&env);
        let mut config = std::collections::HashMap::new();
        config.insert("runtime".to_string(), "did:ma:runtime".to_string());
        config.insert("self".to_string(), "did:ma:runtime#bag".to_string());
        config.insert("root".to_string(), "did:ma:runtime#root".to_string());
        crate::state::set_config(config);

        eval_all(
            r#"
            (remember-child! (make-map "actor" "did:ma:runtime#lamp"
                                        "kind" "thing"
                                        "protocol" "/ma/thing/0.0.1"
                                        "parent" "did:ma:runtime#bag"
                                        "name" "lamp"
                                        "nick" "lamp"
                                        "description" "A lamp."))
            "#,
            &env,
        )
        .unwrap();

        // Item now reports its parent is a bare avatar DID (held in inventory).
        env.define(
            Rc::from("departure_msg"),
            Value::Msg(sample_term_msg(
                "did:ma:runtime#lamp",
                "did:ma:runtime#bag",
                Value::list(vec![Value::symbol(":parent"), Value::list(vec![])]),
            )),
        );

        eval_all(
            r#"
            (define departure-ctx (make-map "actor" "did:ma:runtime#lamp"
                                             "kind" "thing"
                                             "protocol" "/ma/thing/0.0.1"
                                             "parent" "did:ma:avatar"
                                             "name" "lamp"
                                             "nick" "lamp"
                                             "description" "A lamp."))
            ((find-method :parent) (list departure-ctx) departure_msg)
            "#,
            &env,
        )
        .unwrap();

        // Container has forgotten the item.
        assert_eq!(
            eval_all("(child-ctx \"did:ma:runtime#lamp\")", &env).unwrap(),
            Value::Bool(false)
        );
    }

    #[test]
    fn trigger_flat_rule_accepts_numeric_string_condition_from_wire() {
        // Regression: operator sends every RPC argument as CBOR text, so the count
        // in `every 1` arrives as the string "1", not an integer. The old
        // flat-condition parser required a number, failed to consume the
        // condition, and shifted `every`/`1`/`:narrate_to` into the method and
        // text — producing a non-atom symbol in the stored rule that blew up
        // ma-save-state! with "cannot CBOR-encode a non-atom symbol".
        let env = trigger_env();
        install_send_reply_recorders(&env);
        eval_all(r#"(set-prop! "owner" "did:ma:owner")"#, &env).unwrap();
        env.define(
            Rc::from("msg"),
            Value::Msg(sample_msg("did:ma:owner", "did:ma:runtime#trigger-1")),
        );

        eval_all(
            r#"
            ((find-method :trigger)
              (list "say-every" :say "every" "1" :narrate_to "lars  sa noe")
              msg)
            "#,
            &env,
        )
        .unwrap();

        // The rule is persisted via ma-save-state!, so it must be CBOR-encodable.
        crate::state::dump_to_cbor().unwrap();

        let rule = "(car (get-prop \"triggers\"))";
        assert_eq!(
            eval_all("(get-prop \"reply-term:1\")", &env).unwrap(),
            Value::symbol(":ok")
        );
        assert_eq!(
            eval_str(&format!("(map-ref {rule} \"id\")"), &env),
            "say-every"
        );
        assert_eq!(eval_str(&format!("(map-ref {rule} \"on\")"), &env), ":say");
        assert_eq!(eval_int(&format!("(map-ref {rule} \"every\")"), &env), 1);
        assert_eq!(
            eval_str(
                &format!("(symbol->string (map-ref {rule} \"method\"))"),
                &env
            ),
            ":narrate-to"
        );
        assert_eq!(
            eval_str(&format!("(car (map-ref {rule} \"text\"))"), &env),
            "lars  sa noe"
        );
    }

    #[test]
    fn trigger_listing_heals_poisoned_rule_from_old_behaviour() {
        // A poisoned rule — a non-atom method symbol left in memory by an
        // older behaviour version — used to brick the actor: :triggers? replies
        // with the raw stored list, so every reply and every ma-save-state!
        // failed with "cannot CBOR-encode a non-atom symbol". trigger-rules
        // now prunes invalid rules and writes the cleaned list back, so the
        // actor heals itself on the next read.
        let env = trigger_env();
        install_send_reply_recorders(&env);
        eval_all(r#"(set-prop! "owner" "did:ma:owner")"#, &env).unwrap();
        // Simulate the poisoned state the old parser left behind: the
        // un-consumed condition word `every` shifted into the method position.
        eval_all(
            r#"(set-prop! "triggers"
                 (list (make-map "id" "say-every"
                                 "on" ":say"
                                 "method" 'every
                                 "text" (list "1" :narrate_to "hello")
                                 "every" 1)))"#,
            &env,
        )
        .unwrap();

        env.define(
            Rc::from("msg"),
            Value::Msg(sample_msg("did:ma:owner", "did:ma:runtime#trigger-1")),
        );
        eval_all(r#"((find-method :triggers?) '() msg)"#, &env).unwrap();

        // The reply is a clean, CBOR-encodable list — no non-atom symbol.
        let reply = eval_all("(get-prop \"reply-term:1\")", &env).unwrap();
        crate::cbor::encode(&reply).unwrap();
        // The stored state healed: the poisoned rule is gone and the whole
        // props table saves again.
        assert_eq!(
            eval_all("(trigger-rules)", &env).unwrap(),
            Value::list(vec![])
        );
        crate::state::dump_to_cbor().unwrap();

        // A fresh :trigger set also succeeds on the healed state.
        eval_all(
            r#"
            ((find-method :trigger)
              (list "say-every" :say "every" "1" :narrate_to "lars (did-name) sa noe")
              msg)
            "#,
            &env,
        )
        .unwrap();
        assert_eq!(
            eval_all("(get-prop \"reply-term:2\")", &env).unwrap(),
            Value::symbol(":ok")
        );
        crate::state::dump_to_cbor().unwrap();
    }

    #[test]
    fn trigger_rule_without_verb_atom_is_rejected_not_crashing() {
        // A method word without a colon (e.g. `lock`) normalises to a bare
        // symbol with no CBOR representation. Such a rule must be rejected at
        // setup ("invalid trigger rule"), never stored and crashed on
        // ma-save-state!.
        let env = trigger_env();
        install_send_reply_recorders(&env);
        eval_all(r#"(set-prop! "owner" "did:ma:owner")"#, &env).unwrap();
        env.define(
            Rc::from("msg"),
            Value::Msg(sample_msg("did:ma:owner", "did:ma:runtime#trigger-1")),
        );

        eval_all(
            r#"
            ((find-method :trigger)
              (list "bad" :say "once" "lock" "hello")
              msg)
            "#,
            &env,
        )
        .unwrap();

        assert_eq!(
            eval_all("(trigger-rules)", &env).unwrap(),
            Value::list(vec![])
        );
        assert!(eval_bool(
            "(equal? (car (get-prop \"reply-term:1\")) :error)",
            &env
        ));
        crate::state::dump_to_cbor().unwrap();
    }

    #[test]
    fn trigger_random_rule_accepts_numeric_string_max_on_a_counter() {
        // operator sends every RPC argument as CBOR text, so `random 10` delivers
        // the string "10", not an integer. A random rule is a counter rule
        // with a random condition: the counter stays in the `on` slot, no
        // #scheduler schedule is registered, and the rule persists via
        // ma-save-state!.
        let env = trigger_env();
        install_send_reply_recorders(&env);
        eval_all(r#"(set-prop! "owner" "did:ma:owner")"#, &env).unwrap();
        env.define(
            Rc::from("msg"),
            Value::Msg(sample_msg("did:ma:owner", "did:ma:runtime#trigger-1")),
        );

        eval_all(
            r#"
            ((find-method :trigger)
              (list "cat-random" :say "random" "10" :narrate "a cat walks past")
              msg)
            "#,
            &env,
        )
        .unwrap();

        // The rule is persisted via ma-save-state!, so it must be CBOR-encodable.
        crate::state::dump_to_cbor().unwrap();

        assert_eq!(
            eval_all("(get-prop \"reply-term:1\")", &env).unwrap(),
            Value::symbol(":ok")
        );
        let rule = "(car (get-prop \"triggers\"))";
        assert_eq!(
            eval_str(&format!("(map-ref {rule} \"id\")"), &env),
            "cat-random"
        );
        assert_eq!(eval_str(&format!("(map-ref {rule} \"on\")"), &env), ":say");
        assert_eq!(eval_int(&format!("(map-ref {rule} \"random\")"), &env), 10);
        // A random rule is not scheduler-driven: nothing is sent at setup.
        assert_eq!(
            eval_all("(get-prop \"sent-count\")", &env).unwrap(),
            Value::Bool(false)
        );

        // Re-adding the same rule replaces rather than duplicates.
        eval_all(
            r#"
            ((find-method :trigger)
              (list "cat-random" :say "random" "10" :narrate "a cat walks past")
              msg)
            "#,
            &env,
        )
        .unwrap();
        assert_eq!(eval_int("(list-length (trigger-rules))", &env), 1);
    }

    #[test]
    fn stdlib_ctx_shape_and_arg_helpers_are_general() {
        let env = new_root_env();
        eval_all(include_str!("../stdlib.ma"), &env).unwrap();

        assert!(eval_bool(
            r#"(ctx-shape-valid?
                 (make-map "kind" "thing"
                           "parent" "did:ma:runtime#room"
                           "protocol" "/ma/thing/0.0.1"
                           "name" "lamp"
                           "nick" "Lampy"))"#,
            &env
        ));
        assert!(!eval_bool(
            r#"(ctx-shape-valid?
                 (make-map "kind" "thing"
                           "parent" "did:ma:runtime#room"
                           "protocol" "/ma/thing/0.0.1"
                           "nick" 12))"#,
            &env
        ));
        assert_eq!(
            eval_str("(arg-at-or-false (list \"a\" \"b\") 1)", &env),
            "b"
        );
        assert_eq!(
            eval_all("(arg-at-or-false (list \"a\") 4)", &env).unwrap(),
            Value::Bool(false)
        );
    }

    #[test]
    fn actor_shared_prop_and_global_key_helpers_preserve_fallbacks() {
        let env = node_env();
        assert_eq!(
            eval_str(r#"(prop-value-or "missing" "fallback")"#, &env),
            "fallback"
        );
        eval_all(r#"(set-prop! "empty-prop" "")"#, &env).unwrap();
        assert_eq!(
            eval_str(r#"(prop-value-or "empty-prop" "fallback")"#, &env),
            ""
        );

        let mut config = std::collections::HashMap::new();
        config.insert("global_key".to_string(), "sesame".to_string());
        crate::state::set_config(config.clone());
        assert_eq!(eval_str("(global-key)", &env), "sesame");
        config.insert("global_key".to_string(), "".to_string());
        crate::state::set_config(config);
        assert_eq!(eval_all("(global-key)", &env).unwrap(), Value::Bool(false));
    }

    #[test]
    fn node_shared_parent_about_and_orphan_helpers_are_consistent() {
        let env = node_env();
        eval_all(
            r#"
            (set-prop! "name" "Lamp")
            (set-prop! "description" "Brass")
            (set-prop! "owner" "did:ma:owner")
            (set-prop! "parent" "did:ma:runtime#room")
            "#,
            &env,
        )
        .unwrap();
        assert_eq!(eval_str("(node-parent-text)", &env), "did:ma:runtime#room");
        assert_eq!(
            eval_str(r#"(node-about-text "")"#, &env),
            "Lamp\nBrass\nowner: did:ma:owner\nparent: did:ma:runtime#room"
        );
        assert_eq!(eval_str("(node-look-text)", &env), "Lamp\nBrass");
        eval_all(r#"(set-prop! "parent" "")"#, &env).unwrap();
        assert_eq!(eval_str("(node-parent-text)", &env), "(none)");
        assert!(eval_bool(
            r#"(node-orphanable-child-ctx? (make-map "kind" "thing"))"#,
            &env
        ));
        assert!(eval_bool(
            r#"(node-orphanable-child-ctx? (make-map "kind" "trigger"))"#,
            &env
        ));
        assert!(!eval_bool(
            r#"(node-orphanable-child-ctx? (make-map "kind" "room"))"#,
            &env
        ));
    }

    #[test]
    fn node_roll_call_argument_validator_accepts_only_known_forms() {
        let env = node_env();
        assert!(eval_bool("(roll-call-arguments-valid? '())", &env));
        assert!(eval_bool(
            r#"(roll-call-arguments-valid? (list "begin"))"#,
            &env
        ));
        assert!(eval_bool(
            r#"(roll-call-arguments-valid? (list "begin" "5"))"#,
            &env
        ));
        assert!(eval_bool(
            r#"(roll-call-arguments-valid? (list "end"))"#,
            &env
        ));
        assert!(!eval_bool(
            r#"(roll-call-arguments-valid? (list "begin" "soon"))"#,
            &env
        ));
        assert!(!eval_bool(
            r#"(roll-call-arguments-valid? (list "end" "extra"))"#,
            &env
        ));
        assert!(!eval_bool(
            r#"(roll-call-arguments-valid? (list "start"))"#,
            &env
        ));
    }

    #[test]
    fn root_shared_transfer_validators_and_event_sender_are_generic() {
        let env = root_actor_env();
        let ctx = r#"(make-map "id" "req-1"
                              "requestor" "did:ma:alice"
                              "item" "did:ma:runtime#item"
                              "container" "did:ma:runtime#box")"#;
        assert!(eval_bool(&format!("(put-ctx-valid? {ctx})"), &env));
        assert!(eval_bool(&format!("(take-ctx-valid? {ctx})"), &env));
        assert!(!eval_bool(
            r#"(put-ctx-valid? (make-map "id" "req-1"
                                          "requestor" "bad"
                                          "item" "did:ma:runtime#item"
                                          "container" "did:ma:runtime#box"))"#,
            &env
        ));
        eval_all(
            &format!("(send-put-event! {ctx} \"failed\" \"full\")"),
            &env,
        )
        .unwrap();
        assert_eq!(
            eval_str(r#"(get-prop "sent-target")"#, &env),
            "did:ma:alice"
        );
        assert!(eval_bool(
            r#"(equal? (car (get-prop "sent-term")) :put-event)"#,
            &env
        ));
        assert!(eval_bool(
            r#"(equal? (ctx-text (cadr (get-prop "sent-term")) "status") "failed")"#,
            &env
        ));
        assert!(eval_bool(
            r#"(equal? (ctx-text (cadr (get-prop "sent-term")) "reason") "full")"#,
            &env
        ));
    }

    #[test]
    fn trigger_shared_rule_helpers_parse_did_and_render_messages() {
        let env = trigger_env();
        assert_eq!(
            eval_str(
                r#"(car (parse-did-arg (list "did" "did:ma:alice" "every" "2")))"#,
                &env
            ),
            "did:ma:alice"
        );
        assert!(eval_bool(
            r#"(equal? (cdr (parse-did-arg (list "did" "did:ma:alice" "every" "2")))
                        (list "every" "2"))"#,
            &env
        ));
        assert!(!eval_bool(
            r#"(car (parse-did-arg (list "every" "2")))"#,
            &env
        ));
        assert!(eval_bool(
            r#"(equal? (rule-message :narrate "did:ma:alice" '() (make-map))
                        (list :narrate))"#,
            &env
        ));
        assert!(eval_bool(
            r#"(equal? (rule-message :narrate "did:ma:alice" (list "hi") (make-map))
                        (list :narrate "hi"))"#,
            &env
        ));
        assert!(eval_bool(
            r#"(equal? (rule-message :narrate-to "did:ma:alice" '() (make-map))
                        (list :narrate-to "did:ma:alice"))"#,
            &env
        ));
    }

    #[test]
    fn passage_shared_fill_and_unlock_helpers_validate_inputs() {
        let env = exit_env();
        eval_all(r#"(set-prop! "lock-secret" "open sesame")"#, &env).unwrap();
        assert!(eval_bool(r#"(unlock-secret-valid? "open sesame")"#, &env));
        assert!(!eval_bool(r#"(unlock-secret-valid? "nope")"#, &env));
        assert!(!eval_bool("(unlock-secret-valid? #f)", &env));
        assert_eq!(
            eval_str("(fill-request-error #f #f #f 0)", &env),
            "invalid fill request"
        );
    }
}
