; ma-scheme actor library.
;
; Composed by /ma/scheme/actor/0.0.1 above the generic stdlib. This layer may
; use actor host functions and runtime configuration, but not persisted state.

; Signal/verb term helpers (ma-scheme-v1.md §6).
(define (verb-of term) (if (pair? term) (car term) term))
(define (args-of term) (if (pair? term) (cdr term) '()))

; Lambda-ma identity helpers. Room ownership is directly DID based.

(define (self) (ma-get-config-key "self"))
; derive current runtime from spatial here-prop; fall back to plugin load-time config
(define (runtime)
  (or (actor-runtime (get-prop "here"))
      (ma-get-config-key "runtime")))
(define (root)
  (let ((configured (ma-get-config-key "root")))
    (if configured configured (entity-url "root"))))

(define (entity-url fragment)
  (string-append (runtime) "#" fragment))

(define (is-did? value)
  (and (string? value)
       (string-prefix? "did:ma:" value)
       (not (string-contains? "#" value))))

(define (canonical-actor actor)
  (if (and actor (string-prefix? "#" actor))
      (string-append (runtime) actor)
      actor))

(define (config-actor actor)
  (cond ((not actor) #f)
        ((string-prefix? "did:ma:" actor) actor)
        ((string-prefix? "#" actor) (string-append (runtime) actor))
        (else (string-append (runtime) "#" actor))))

(define (same-actor? a b)
  (equal? (canonical-actor a) (canonical-actor b)))

; A local actor is hosted by this runtime, not by the room named in `here`,
; which can belong to another runtime after a cross-runtime passage.
(define (local-actor-ref? actor)
  (and (string? actor)
  (string-prefix? (string-append (host-runtime) "#") actor)))

; A DID-URL's fragment is optional (W3C DID Core §3.2): a bare DID
; `did:ma:<ipns>` is itself a valid DID-URL. `msg.from` is always a DID-URL,
; so callers must not reject a value merely for lacking a `#`.
(define (is-did-url? actor)
  (and (string? actor)
       (string-prefix? "did:ma:" actor)))

(define (actor-runtime actor)
  (if (is-did-url? actor)
      (car (string-split actor "#"))
      #f))

; The `#root` of the runtime that hosts `actor` (its full DID's base), used to
; recognise a relay whose authority derives from that actor's runtime rather
; than our own host runtime — see take-relay-authorised? in node.ma.
(define (actor-runtime-root actor)
  (let ((base (actor-runtime actor)))
    (and base (string-append base "#root"))))

; The runtime that hosts this plugin, as opposed to the runtime of the room we
; happen to be present in. A cross-runtime passage can leave `here` naming a
; room on another runtime, but runtime services such as #scheduler live on the
; host runtime and only dispatch back to entities it hosts. Use this for
; #scheduler traffic and scheduler identity checks; keep (runtime) for spatial
; references.
(define (host-runtime)
  (or (actor-runtime (self)) (ma-get-config-key "runtime")))

(define (scheduler-url)
  (string-append (host-runtime) "#scheduler"))

(define RUNTIME_CTX_KEY "ctx")

(define (runtime-ctx-valid? ctx)
  (if (map? ctx)
      (let ((ctx-runtime (ctx-text ctx "runtime"))
            (ctx-root (ctx-text ctx "root"))
            (ctx-entrance (ctx-text ctx "entrance"))
            (ctx-scheduler (ctx-text ctx "scheduler"))
            (ctx-rev (map-ref ctx "rev" #f)))
        (and (is-did? ctx-runtime)
             (equal? ctx-root (string-append ctx-runtime "#root"))
             (is-did-url? ctx-entrance)
             (or (not ctx-scheduler) (is-did-url? ctx-scheduler))
             (number? ctx-rev)))
      #f))

(define (runtime-ctx-rev ctx)
  (let ((value (if (map? ctx) (map-ref ctx "rev" #f) #f)))
    (if (number? value) value -1)))

(define (runtime-ctx-newer? ctx previous)
  (or (not previous)
      (> (runtime-ctx-rev ctx) (runtime-ctx-rev previous))))

(define (stored-runtime-ctx)
  (let ((ctx (get-prop RUNTIME_CTX_KEY)))
    (if (runtime-ctx-valid? ctx) ctx #f)))

(define (runtime-ctx-sender-valid? ctx msg)
  (let ((previous (stored-runtime-ctx)))
    (and (runtime-ctx-valid? ctx)
         (equal? (ctx-text ctx "runtime") (runtime))
         (same-actor? (msg-from msg) (ctx-text ctx "root"))
         (or (not previous)
             (same-actor? (msg-from msg) (ctx-text previous "root"))))))

(define (install-runtime-ctx! ctx)
  (begin
    (set-prop! RUNTIME_CTX_KEY ctx)
    (ma-save-state!)))

(define (entity-live? actor)
  (and actor (ma-entity-exists? (canonical-actor actor))))

(define (dead-local-actor? actor)
  (and (local-actor-ref? actor) (not (entity-live? actor))))

(define (ctx-sender-valid? ctx msg)
  (let ((did (ctx-text ctx "did"))
        (actor (ctx-text ctx "actor"))
        (from (msg-from msg)))
    (cond ((non-empty-string? did)
           (equal? from did))
          ((non-empty-string? actor)
           (same-actor? actor from))
          (else #f))))

(define (msg-from-owner? owner msg)
  (equal? (msg-from msg) owner))

; Case-insensitive string equality for matching actor labels and names.
(define (casefold-text-match? a b)
  (and (string? a)
       (string? b)
       (equal? (string-downcase a) (string-downcase b))))

(define (canonical-entry entry)
  (canonical-actor entry))

(define (same-entry? a b)
  (equal? (canonical-entry a) (canonical-entry b)))

(define (member-entry? entry xs)
  (cond ((null? xs) #f)
        ((same-entry? entry (car xs)) #t)
        (else (member-entry? entry (cdr xs)))))

(define (unique-entries xs)
  (let loop ((rest xs) (acc '()))
    (cond ((null? rest) acc)
          ((member-entry? (car rest) acc) (loop (cdr rest) acc))
          (else (loop (cdr rest) (cons (canonical-entry (car rest)) acc))))))

(define (unique-actor-entries xs)
  (unique-entries (unique-string-entries xs)))

(define (without-entries xs drop)
  (cond ((null? xs) '())
        ((member-entry? (car xs) drop)
         (without-entries (cdr xs) drop))
        (else
         (cons (car xs) (without-entries (cdr xs) drop)))))

(define (reply-ok msg)
  (ma-reply! msg :ok))

(define (reply-ok-with msg payload)
  (ma-reply! msg (list :ok payload)))

(define (reply-error msg text)
  (ma-reply! msg (list :error text)))

(define (reply-user-ok msg did text)
  (reply-ok-with msg text))

(define (reply-user-error msg did text)
  (reply-error msg text))

(define (claim-delegated-did-arg? args msg)
  #f)

(define (claim-caller-did args msg)
  (if (claim-delegated-did-arg? args msg)
      (car args)
      (msg-from msg)))

(define (claim-command-args args msg)
  (if (claim-delegated-did-arg? args msg)
      (cdr args)
      args))

(define (prop-value-or key fallback)
  (let ((value (get-prop key)))
    (if value value fallback)))

(define (actor-prop-or-none key)
  (let ((value (get-prop key)))
    (if (and value (not (equal? value ""))) value "(none)")))

; Runtime-wide break-glass key, read from the daemon's ma.yaml and never
; writable over CRUD. Absent or empty disables it.
(define (global-key)
  (let ((value (ma-get-config-key "global_key")))
    (if (non-empty-string? value) value #f)))

(define (actor-config-or-none key)
  (let ((value (ma-get-config-key key)))
    (if (and value (not (equal? value ""))) value "(none)")))

(define (actor-name) (actor-prop-or-none "name"))
(define (actor-description) (actor-prop-or-none "description"))
(define (actor-kind) (actor-config-or-none "kind"))

(define (actor-owner) (actor-prop-or-none "owner"))

(define (owner-authority)
  (let ((owner (get-prop "owner")))
    (if owner owner (get-prop "did"))))

(define (owner-authorised? msg)
  (let ((owner (owner-authority)))
    (and owner (msg-from-owner? owner msg))))

(define (handle-actor-owner args msg)
  (reply-ok-with msg (actor-owner)))

(define (handle-actor-text-prop! key getter args msg)
  (cond ((null? args)
         (reply-ok-with msg (getter)))
        ((owner-authorised? msg)
         (set-prop! key (join-words args))
         (ma-save-state!)
         (reply-ok-with msg (getter)))
        (else
         (reply-error msg (string-append "only owner may set " key)))))

(define (handle-actor-name args msg)
  (if (and (not (null? args)) (is-did-url? (join-words args)))
      (reply-error msg "name must not be a DID or DID-URL")
      (handle-actor-text-prop! "name" actor-name args msg)))

(define (handle-actor-description args msg)
  (handle-actor-text-prop! "description" actor-description args msg))

(define (handle-actor-kind args msg)
  (if (null? args)
      (reply-ok-with msg (actor-kind))
      (reply-error msg "kind is read-only")))

(define (handle-actor-owner? args msg)
  (if (null? args)
      (reply-ok-with msg (string-append "Owner: " (actor-owner)))
      (reply-error msg "usage: :owner?")))

(define (handle-actor-behaviour-query! msg)
  (let ((current (ma-get-config-key "behaviour")))
    (if current
        (reply-ok-with msg current)
        (reply-ok-with msg "No custom behaviour is set for this actor."))))

(define (handle-actor-behaviour-set! cid msg)
  (let ((actor-owner (get-prop "owner")))
    (cond ((not actor-owner)
           (reply-error msg "This actor is unowned. Claim it before editing behaviour."))
          ((not (msg-from-owner? actor-owner msg))
           (reply-error msg "Only this actor's owner can edit behaviour."))
          (else
           (ma-set-behaviour! cid)
           (reply-ok-with msg "Behaviour update queued.")))))

(define (handle-actor-behaviour! args msg)
  (cond ((null? args)
         (handle-actor-behaviour-query! msg))
        ((null? (cdr args))
         (handle-actor-behaviour-set! (car args) msg))
        (else
         (reply-error msg "Usage: behaviour /ipfs/<cid>"))))

(define (on-signal term)
  #f)

(define *methods* '())
(define *default-method* #f)
(define *rpc-methods* '())
(define *cmd-methods* '())
(define *meta-methods* '())

(define (method-member? verb xs)
  (cond ((null? xs) #f)
        ((equal? verb (car xs)) #t)
        (else (method-member? verb (cdr xs)))))

(define (add-method-entry entries verb)
  (if (method-member? verb entries)
      entries
      (list-append entries (list verb))))

(define (remove-method-entry entries verb)
  (cond ((null? entries) '())
        ((equal? verb (car entries)) (remove-method-entry (cdr entries) verb))
        (else (cons (car entries) (remove-method-entry (cdr entries) verb)))))

(define (remove-method-pairs entries verb)
  (cond ((null? entries) '())
        ((equal? verb (car (car entries))) (remove-method-pairs (cdr entries) verb))
        (else (cons (car entries) (remove-method-pairs (cdr entries) verb)))))

(define (forget-method-category! verb)
  (set! *rpc-methods* (remove-method-entry *rpc-methods* verb))
  (set! *cmd-methods* (remove-method-entry *cmd-methods* verb))
  (set! *meta-methods* (remove-method-entry *meta-methods* verb)))

(define (unset-method! verb)
  (set! *methods* (remove-method-pairs *methods* verb))
  (forget-method-category! verb))

(define (set-categorised-method! verb fn kind)
  (set-method! verb fn)
  (forget-method-category! verb)
  (cond ((equal? kind :rpc)
         (set! *rpc-methods* (add-method-entry *rpc-methods* verb)))
        ((equal? kind :cmd)
         (set! *cmd-methods* (add-method-entry *cmd-methods* verb)))
        ((equal? kind :meta)
         (set! *meta-methods* (add-method-entry *meta-methods* verb)))
        (else #f)))

(define (set-method! verb fn)
  (set! *methods* (cons (cons verb fn) *methods*)))

(define (set-rpc-method! verb fn)
  (set-categorised-method! verb fn :rpc))

(define (set-cmd-method! verb fn)
  (set-categorised-method! verb fn :cmd))

(define (set-meta-method! verb fn)
  (set-categorised-method! verb fn :meta))

(define (set-internal-rpc-method! verb fn)
  (set-method! verb fn)
  (forget-method-category! verb))

(define (actor-rpcs) *rpc-methods*)
(define (actor-cmds) *cmd-methods*)
(define (actor-metas) *meta-methods*)

(define (actor-api)
  (list (list :rpcs? (actor-rpcs))
        (list :cmds? (actor-cmds))
        (list :metas? (actor-metas))))

(define (handle-actor-rpcs? args msg)
  (reply-ok-with msg (actor-rpcs)))

(define (handle-actor-cmds? args msg)
  (reply-ok-with msg (actor-cmds)))

(define (handle-actor-metas? args msg)
  (reply-ok-with msg (actor-metas)))

(define (handle-actor-api? args msg)
  (reply-ok-with msg (actor-api)))

(set-rpc-method! :name handle-actor-name)
(set-rpc-method! :description handle-actor-description)
(set-rpc-method! :kind? handle-actor-kind)
(set-rpc-method! :owner handle-actor-owner)
(set-rpc-method! :owner? handle-actor-owner?)
(define (handle-runtime-ctx-value! ctx previous msg)
  (cond ((not (runtime-ctx-sender-valid? ctx msg))
         (reply-error msg "runtime ctx must come from its configured full root DID-URL"))
        ((< (runtime-ctx-rev ctx) (runtime-ctx-rev previous))
         (reply-error msg "stale runtime ctx"))
        ((and previous
              (= (runtime-ctx-rev ctx) (runtime-ctx-rev previous))
              (not (equal? ctx previous)))
         (reply-error msg "conflicting runtime ctx revision"))
        (else
         (if (runtime-ctx-newer? ctx previous)
             (install-runtime-ctx! ctx)
             #f)
         (reply-ok msg))))

(define (handle-runtime-ctx! args msg)
  (if (or (null? args) (not (null? (cdr args))))
      (reply-error msg "usage: :ctx <runtime-ctx>")
      (handle-runtime-ctx-value! (car args) (stored-runtime-ctx) msg)))

(set-internal-rpc-method! :ctx handle-runtime-ctx!)
(set-rpc-method! :behaviour handle-actor-behaviour!)
(set-rpc-method! :rpcs? handle-actor-rpcs?)
(set-rpc-method! :cmds? handle-actor-cmds?)
(set-rpc-method! :metas? handle-actor-metas?)
(set-rpc-method! :api? handle-actor-api?)

(define (set-default-method! fn)
  (set! *default-method* fn))

(define (find-method verb)
  (let loop ((table *methods*))
    (cond ((null? table) #f)
          ((equal? (car (car table)) verb) (cdr (car table)))
          (else (loop (cdr table))))))

; Optional pre-dispatch hook. The node layer (/ma/node/0.0.1) overrides this to
; repair a parent handshake that a dropped message left behind; an actor that
; does not extend a node keeps the no-op.
(define (before-dispatch! msg) #f)

(define (dispatch-method! verb args msg)
  (let ((fn (find-method verb)))
    (cond (fn (fn args msg) #t)
          (*default-method* (*default-method* verb args msg) #t)
          (else #f))))

(define (on-message msg)
  (begin-ctx-prop-changes!)
  (before-dispatch! msg)
  (let* ((term (msg-content msg))
         (verb (verb-of term))
         (args (args-of term)))
    (when (dispatch-method! verb args msg)
      (flush-ctx-prop-changes!))
    #f))
