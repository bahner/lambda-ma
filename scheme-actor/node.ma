; ma node library.
;
; Composed by /ma/node/0.0.1 above the state library. A node has one
; authoritative parent and stores authoritative ctx records for its children.

(define (node-parent)
  (let ((value (get-prop "parent")))
    (if (non-empty-string? value) (canonical-actor value) "")))

(define (node-parent-text)
  (let ((parent (node-parent)))
    (if (equal? parent "") "(none)" parent)))

; Shared lock state for containers and passages. Locking is presentation and
; route consent owned by the actor itself, never a parallel child collection.
(define (locked?)
  (equal? (get-prop "locked") "true"))

(define (set-locked! value)
  (set-prop! "locked" (if value "true" "false"))
  (ma-save-state!))

(define (lock-secret)
  (get-prop "lock-secret"))

(define (set-lock-secret! secret)
  (if (non-empty-string? secret)
      (set-prop! "lock-secret" secret)
      #f)
  (ma-save-state!))

; The general `fixed` prop: when true, the node cannot be relocated at all —
; :hold, :set-parent, :put, and the item-side :take relay all refuse. Only the
; owner may set/clear it via :prop, so a fixed node stays put until the owner
; deliberately unlocks it. Recycling is a destroy, not a move, and remains
; available to the owner.
(define (node-fixed?)
  (let ((value (get-prop "fixed")))
    (or (equal? value #t) (equal? value "true"))))

; The general `visible` prop: when false, the node remains a room child (it
; still receives broadcasts and answers direct RPCs) but is hidden from every
; presentation view (look, who?, occupants?, things?, exits?, and name
; resolution). Defaults to "true"; the trigger kind overrides the default.
(define (node-visible)
  (let ((value (get-prop "visible")))
    (if (non-empty-string? value) value "true")))

; ── Node ctx declaration ───────────────────────────────────────────────────
; The prop-backed keys carried in the node ctx. This list is the single
; declaration: node-ctx-for-parent builds the map from it, and
; register-ctx-props! consumes the same list — so adding an attribute here is
; sufficient: a set-prop! change to it automatically re-announces the ctx to
; the parent.
(define node-ctx-prop-keys
  (list "parent" "name" "nick" "description" "visible" "fixed" "here"))

(register-ctx-props! node-ctx-prop-keys)

(define (set-node-parent! actor)
  (if (non-empty-string? actor)
  (set-init-prop! "parent" (canonical-actor actor))
  (del-init-prop! "parent"))
  (ma-save-state!))

(define (node-protocol)
  (let ((value (ma-get-config-key "kind")))
    (if (non-empty-string? value) value "/ma/node/0.0.1")))

(define (node-kind) "actor")

(define (node-name)
  (let ((value (get-prop "name")))
    (if (non-empty-string? value) value (self))))

(define (node-nick)
  (let ((value (get-prop "nick")))
    (if (non-empty-string? value) value (node-name))))

(define (node-description)
  (let ((value (get-prop "description")))
    (if (non-empty-string? value) value "A node.")))

(define (node-about-text extra)
  (string-append
    (node-name) "\n"
    (node-description) "\n"
    "owner: " (if (owner) (owner) "(none)") "\n"
    "parent: " (node-parent-text)
    extra))

(define (node-look-text)
  (string-append (node-name) "\n" (node-description)))

; Cascaded down from the room via handle-node-here! below; carried in our own
; ctx so peers can check same-room co-location without asking root.
(define (node-here)
  (let ((value (get-prop "here")))
    (if (non-empty-string? value) value "")))

  (define (extend-node-ctx ctx) ctx)

; Per-key ctx value for the prop-backed fields. `parent` is handled by
; node-ctx-for-parent (its ctx value is the target-parent argument, not the
; stored prop); the rest read their props with kind-appropriate defaults.
(define (node-ctx-prop-value key)
  (cond ((equal? key "name") (node-name))
        ((equal? key "nick") (node-nick))
        ((equal? key "description") (node-description))
        ((equal? key "visible") (node-visible))
        ((equal? key "fixed") (node-fixed?))
        ((equal? key "here") (node-here))
        (else #f)))

(define (node-ctx-for-parent target-parent)
  (let ((parent (canonical-actor target-parent)))
    (extend-node-ctx
      (let loop ((keys node-ctx-prop-keys)
                 (ctx (make-map "actor" (canonical-actor (self))
                                "kind" (node-kind)
                                "protocol" (node-protocol))))
        (if (null? keys)
            ctx
            (loop (cdr keys)
                  (map-set ctx (car keys)
                           (if (equal? (car keys) "parent")
                               parent
                               (node-ctx-prop-value (car keys))))))))))

(define (node-ctx)
  (node-ctx-for-parent (node-parent)))

; A :child ack's own actor/parent fields must always name the child and us
; (ma-lambda-ma-v1.md sec 6), so our own richer self-description can only
; travel as a nested extra field, never by replacing those top-level ones.
(define (child-ack-ctx child-side-ctx)
  (map-set child-side-ctx "parent-ctx" (node-ctx)))

(define (send-fresh-child-ctx! actor)
  (let ((stored (child-ctx actor)))
    (if (map? stored)
        (ma-send! (canonical-actor actor) (list :child (child-ack-ctx stored)))
        #f)))

; Any parent whose own presentation changes pushes a fresh :child to every
; current child - e.g. a held lamp learns its holder's new nick, not just a
; room's occupants. Callable by any kind, not only room.ma.
(define (broadcast-ctx-to-children!)
  (let loop ((ctxs (child-ctxs)))
    (if (null? ctxs)
        #f
        (begin
          (send-fresh-child-ctx! (ctx-text (car ctxs) "actor"))
          (loop (cdr ctxs))))))

(define (ctx-props-changed! keys)
  (begin
    (node-repair-parent-handshake!)
    (broadcast-ctx-to-children!)))

(define (set-node-prop! key value)
  (if (equal? value "")
      (del-prop! key)
      (set-prop! key value))
  (ma-save-state!))

(define (set-node-prop-from-ctx! ctx key)
  (let ((value (ctx-text ctx key)))
    (if (non-empty-string? value)
        (set-init-prop! key value)
        #f)))

; Cached beside the derived name/nick/description fields so a composed actor
; can introspect its parent's own kind/occupants/etc. later (e.g. a room's
; full ctx), not just the trimmed fields node.ma mirrors. Extracted from the
; nested "parent-ctx" field child-ack-ctx embeds in every :child message;
; cleared (not left stale) when a new parent's ack carries none, e.g. a bare
; avatar holder.
(define (parent-ctx) (get-prop "parent-ctx"))

(define (set-parent-ctx! ctx)
  (let ((nested (map-ref ctx "parent-ctx" #f)))
    (if (map? nested)
        (set-prop! "parent-ctx" nested)
        (del-prop! "parent-ctx"))
    (ma-save-state!)))

(define (parent-kind)
  (if (map? (parent-ctx)) (ctx-text (parent-ctx) "kind") ""))

(define (parent-has-child? did)
  (let loop ((ctxs (if (map? (parent-ctx))
                       (map-values (map-ref (parent-ctx) "children" (make-map)))
                       '())))
    (cond ((null? ctxs) #f)
          ((same-actor? (ctx-text (car ctxs) "actor") did) #t)
          (else (loop (cdr ctxs))))))

; :hold's sole gate: presence in the room's authoritative children map.
; Parent ctx is still a cached snapshot, but it contains no parallel `who`
; list; membership is derived lazily by iterating the room's children.
(define (node-same-room-as-parent? did)
  (or (not (equal? (parent-kind) "room"))
      (parent-has-child? did)))

(define (apply-node-parent-ctx! ctx)
  (begin
    (set-parent-ctx! ctx)
    (set-node-prop-from-ctx! ctx "name")
    (set-node-prop-from-ctx! ctx "nick")
    (set-node-prop-from-ctx! ctx "description")))

; The committed parent, when it is a room, is this node's spatial location.
; Rooms push :here on admission, but an unchanged re-announcement (startup
; roll-call, handshake repair) does not, so a stale here left by an abandoned
; or superseded cross-runtime move would otherwise persist and make (runtime)
; name the wrong runtime. Keep here in step with the committed room parent.
(define (sync-node-here-to-parent!)
  (if (and (equal? (parent-kind) "room")
           (non-empty-string? (node-parent))
           (not (equal? (node-here) (node-parent))))
      (begin
        (set-prop! "here" (node-parent))
        (ma-save-state!))
      #f))

(define (node-delegated-did-arg? args msg)
  (and (not (null? args))
       (is-did? (car args))
       (or (local-actor-ref? (msg-from msg))
           (node-caller-is-parent? msg))))

(define (node-effective-did args msg)
  (if (node-delegated-did-arg? args msg)
      (car args)
      (msg-from msg)))

(define (node-effective-args args msg)
  (if (node-delegated-did-arg? args msg)
      (cdr args)
      args))

(define (node-valid-parent-ref? ref)
  (and (non-empty-string? ref) (is-did-url? ref)))

(define (node-valid-transfer-ctx? ctx)
  (and (actor-ctx-shape? ctx)
       (not (node-room-ctx? ctx))))

(define (node-owner)
  (get-prop "owner"))

(define (node-owner-did? did)
  (let ((value (node-owner)))
    (and value (equal? value did))))

(define (node-owner-or-unowned? did)
  (let ((value (node-owner)))
    (or (not value) (equal? value did))))

(define (node-caller-is-parent? msg)
  (let ((current (node-parent)))
    (and (non-empty-string? current)
         (same-actor? (msg-from msg) current))))

(define (node-orphan-owner-recovery? did)
  (and (equal? (node-parent) "") (node-owner-did? did)))

(define (node-owner-delegation? did msg)
  (and (node-owner-did? did) (msg-from-owner? did msg)))

(define (node-owner-ref-authorised? actor)
  (and (node-owner)
  (equal? (node-owner) actor)))

; Shared owner/claim/recovery-secret state, identical across thing/container/
; agent — kept here once instead of duplicated per kind file.
(define (owner) (node-owner))

(define (set-owner! did)
  (set-prop! "owner" did)
  (ma-save-state!))

(define (recovery-secret) (get-prop "recovery-secret"))

(define (set-recovery-secret! secret)
  (if (or (not secret) (equal? secret ""))
      (del-prop! "recovery-secret")
      (set-prop! "recovery-secret" secret))
  (ma-save-state!))

(define (owner-caller? msg)
  (let ((o (owner)))
    (and o (msg-from-owner? o msg))))

; Shared :prop — the owner may set any prop key except the protocol-managed
; ones. An unowned node has no owner to defend it, so any caller may set its
; props (mirroring the transfer gate's unowned openness); once claimed, only
; the owner may. Kinds with a different authorisation contract override
; `prop-caller-authorised?` instead of re-registering the verb.
(define (prop-caller-authorised? msg)
  (or (owner-caller? msg)
      (not (node-owner))))

; Structural/security props owned by their own protocol verbs (:claim,
; :parent/:child, :lock, :here, :ctx, …) — never writable via :prop.
(define (protected-prop? key)
  (member-string? key
    '("owner" "parent" "parent-ctx" "children" "here"
      "recovery-secret" "lock-secret" "locked" "closed"
      "ctx" "src" "dst")))

; Handlers registered by bare name are dispatched args-first (`(fn args msg)`),
; matching handle-node-owner and handle-node-parent? — keep the parameter order
; (args msg), never the (msg args) of the per-kind lambda wrappers.
(define (handle-node-prop! args msg)
  (cond ((not (prop-caller-authorised? msg))
         (reply-error msg "not authorised to edit props"))
        ((or (null? args) (not (non-empty-string? (car args))))
         (reply-error msg "usage: :prop <key> [value]"))
        ((protected-prop? (car args))
         (reply-error msg (string-append (car args) " is a protected prop")))
        (else
         (begin
           (set-node-prop! (car args) (join-words (cdr args)))
           (reply-ok msg)))))

; Shared :owner/:owner?/:set-recovery-secret/:claim bodies — identical across
; thing/container/agent, kept here once instead of duplicated per kind file.
(define (handle-node-owner args msg)
  (reply-ok-with msg (if (owner) (owner) "(none)")))

(define (handle-node-owner? args msg)
  (if (null? args)
      (reply-ok-with msg (string-append "Owner: " (if (owner) (owner) "(none)")))
      (begin
        (ma-send! (canonical-actor (car args)) (list :print (string-append "Owner: " (if (owner) (owner) "(none)"))))
        (reply-ok msg))))

(define (handle-node-set-recovery-secret! args msg)
  (if (owner-caller? msg)
      (begin
        (set-recovery-secret! (if (null? args) "" (join-words args)))
        (reply-ok-with msg "recovery secret updated"))
      (reply-error msg "only owner may set recovery secret")))

(define (handle-node-claim! args msg)
  (let ((stored (recovery-secret))
        (did (claim-caller-did args msg))
        (claim-args (claim-command-args args msg)))
    (cond ((not (or (null? claim-args) (null? (cdr claim-args))))
           (reply-user-error msg did "usage: :claim [secret]"))
          ((and (not (owner)) (not stored) (null? claim-args))
           (begin
             (set-owner! did)
             (reply-user-ok msg did "claimed")))
          ((and (owner) (null? claim-args))
           (reply-user-error msg did "already claimed. Reclaim with :claim <secret>"))
          ((null? claim-args)
           (reply-user-error msg did "usage: :claim <secret>"))
          ((and stored (equal? (car claim-args) stored))
           (begin
             (set-owner! did)
             (set-recovery-secret! "")
             (reply-user-ok msg did "claimed")))
          (else
           (reply-user-error msg did "claim failed")))))

; An unowned node has no owner to defend it, so anyone may propose a
; transfer for it directly — this is what lets a bare `hold` pick up a
; lying-around thing without first requiring :claim or a parent proxy.
; Claiming ownership on a real "take" is avatar.zscheme's job (it calls
; :claim before proposing itself as parent), not a side effect of this gate.
(define (node-caller-is-local-root? msg)
  (same-actor? (msg-from msg) (root)))

; Cross-runtime take relay. A `:take <take-ctx>` arrives from the root of the
; runtime that hosts the *container* (the container sent `:take-request` to its
; own root), which may differ from our own host root when the container and we
; live in different runtimes. Accept it only when the ctx's `container` is our
; current parent and the sender is that container's runtime root — so a foreign
; runtime cannot hand us to an impostor requestor.
(define (take-relay-authorised? take-ctx msg)
  (let ((container (map-ref take-ctx "container" "")))
    (and (non-empty-string? container)
         (same-actor? container (node-parent))
         (same-actor? (msg-from msg) (actor-runtime-root container)))))

(define (node-transfer-caller-authorised? did msg)
  (or (node-caller-is-parent? msg)
      (node-orphan-owner-recovery? did)
      (node-owner-delegation? did msg)
      (not (node-owner))
      (node-caller-is-local-root? msg)))

(define (node-recycle-caller-authorised? did msg)
  (and (node-owner-did? did)
       (or (node-caller-is-parent? msg)
           (node-owner-delegation? did msg))))

(define (node-parent-admissible? target-parent)
  (and (is-did-url? target-parent)
       (not (same-actor? target-parent (self)))
       (not (node-root?))
       (or (not (equal? (node-protocol) "/ma/room/0.0.1"))
           (same-actor? target-parent (root)))))

; Persistent pending-parent: set when proposing a move, cleared on commit.
; Stored as a prop (not a Scheme global) so it survives across wasm invocations.
; Prevents stale :child broadcasts (e.g. room broadcast-room-ctx! during put)
; from overriding a parent change that is already in flight.
(define (node-pending-parent)
  (let ((value (get-prop "pending-parent")))
    (if (non-empty-string? value) value "")))

(define (set-node-pending-parent! did)
  (if (non-empty-string? did)
      (set-prop! "pending-parent" (canonical-actor did))
      (del-prop! "pending-parent"))
  (ma-save-state!))

(define (propose-node-parent! target-parent)
  (let ((target (canonical-actor target-parent)))
    (if (node-parent-admissible? target)
        (begin
          (node-unconfirm-parent!)
          (set-node-pending-parent! target)
          (ma-send! target (list :parent (node-ctx-for-parent target)))
          #t)
        #f)))

; :hold's target parent is the caller's DID (`msg.from`). `is-did-url?` is a
; cheap format check (is this shaped like a DID-URL), not a validity gate.
(define (node-hold-admissible? target)
  (and (is-did-url? target)
       (not (same-actor? target (self)))))

(define (propose-node-hold! did)
  (if (node-hold-admissible? did)
      (begin
        (node-unconfirm-parent!)
        (set-node-pending-parent! did)
        (ma-send! did (list :parent (node-ctx-for-parent did)))
        #t)
      #f))

(define (announce-node-parent!)
  (let ((current (node-parent)))
    (if (equal? current "")
        #f
        (ma-send! current (list :parent (node-ctx))))))

; Tell the committed parent we are leaving: a departure ctx with an explicitly
; empty "parent" that the parent treats as a child removal. The stored parent
; prop is left intact so a graceful shutdown still restarts with its
; relationship intact. Recycle shares this goodbye before terminating.
(define (node-announce-departure!)
  (let ((current (node-parent)))
    (if (equal? current "")
        #f
        (ma-send! current (list :parent (node-ctx-for-parent ""))))))

; Recycle: say goodbye to the old parent, clear the parent prop, acknowledge
; the caller (the entity is about to terminate, so a silent end makes clients
; wait for a reply timeout), then request self-termination.
(define (node-recycle! msg)
  (node-announce-departure!)
  (set-node-parent! "")
  (reply-ok-with msg "recycled")
  (ma-end))

(define (handle-node-recycle! args msg)
  (let ((did (node-effective-did args msg))
        (rest (node-effective-args args msg)))
    (cond ((not (null? rest))
           (reply-error msg "usage: :recycle <did>"))
          ((not (node-recycle-caller-authorised? did msg))
           (reply-error msg
                        (string-append "only owner may recycle this " (node-kind))))
          (else
           (node-recycle! msg)))))

; ── Parent handshake repair ────────────────────────────────────────────────
; A :start announcement can be lost: entities are loaded one at a time, so a
; child whose :start runs before its parent has been registered is answered
; with "unknown entity fragment" instead of a delivered handshake. The reverse
; also happens when a parent forgets a node that still names it. Either way the
; child keeps a `parent` prop its parent does not agree with, and the parent's
; roll-call cannot repair it because it only contacts children it already
; knows.
;
; Track in memory whether the current parent has acknowledged us this load. A
; :child from the parent sets it; until then, every ordinary inbound message
; re-announces (or re-proposes a still-pending target) through the normal
; handshake. A repeated :parent is already required to be idempotent (the
; parent re-confirms), so this only repairs lost messages and costs nothing
; once the handshake succeeds. Replies are skipped to avoid an
; announce/error-reply loop when the named parent no longer exists.
(define parent-confirmed? #f)

(define (node-confirm-parent!)
  (set! parent-confirmed? #t))

(define (node-unconfirm-parent!)
  (set! parent-confirmed? #f))

(define (before-dispatch! msg)
  (let ((verb (verb-of (msg-content msg))))
    (if (or parent-confirmed?
            (equal? verb :child)
            (equal? verb :phone-home)
            (non-empty-string? (msg-reply-to msg)))
        #f
        (node-repair-parent-handshake!))))

; A committed parent is re-announced; a handshake still in flight is
; re-proposed to its pending target instead. Preferring the pending target is
; what keeps a move from resurrecting the actor in the room it just left: until
; the destination's :child commits, `node-parent` still names that old room.
; A proposal whose answer never arrived (e.g. a bootstrap room whose :start ran
; before root was registered) is also re-proposed from its pending target. Both
; paths are idempotent.
(define (node-repair-parent-handshake!)
  (let ((pending (node-pending-parent)))
    (cond ((non-empty-string? pending)
           (propose-node-parent! pending))
          ((non-empty-string? (node-parent))
           (announce-node-parent!))
          (else #f))))

; Overridden by a node kind that has a relocation in flight (agent.ma). While
; true, the committed parent must not be told we are still there.
(define (node-parent-change-blocked?) #f)

; A fresh load abandons any handshake that was in flight when the previous
; process ended: the room's grants and the passage's traversals are memory-only
; too, so a stale pending target must not outlive the restart. Re-establish the
; committed relationship instead.
(define (node-start-handshake!)
  (begin
    (set-node-pending-parent! "")
    (announce-node-parent!)))

; Unconditional fire-and-forget cascade: every child learns its current room.
; A room may initiate this manually as its own authority, without requiring a
; parent gate. Other nodes still require the normal parent check.
(define (room-node?)
  (equal? (node-protocol) "/ma/room/0.0.1"))

(define (send-here-to-children! here)
  (let loop ((ctxs (child-ctxs)))
    (when (not (null? ctxs))
      (ma-send! (canonical-actor (ctx-text (car ctxs) "actor"))
                (list :here here))
      (loop (cdr ctxs)))))

(define (handle-node-here! args msg)
  (cond ((null? args)
         (reply-error msg "usage: :here <room-did-url>"))
        ((and (not (room-node?))
              (not (node-caller-is-parent? msg)))
         (reply-error msg "only parent may send :here"))
        ((not (is-did-url? (car args)))
         (reply-error msg ":here requires a room DID-URL"))
        (else
         (set-prop! "here" (car args))
         (ma-save-state!)
         (send-here-to-children! (car args))
         (reply-ok msg))))

(set-meta-method! :here handle-node-here!)

; A room repair asks a child with the short existing :report-parent form to
; reannounce through the normal parent handshake. The scheduler's older
; three-argument probe form keeps its :parent-report reply unchanged.
(define (handle-node-report-parent! args msg)
  (let ((count (list-length args)))
    (cond ((and (= count 1) (same-actor? (car args) (node-parent)))
           ; A pending move means that committed parent is no longer the one to
           ; announce to: the repair targets the destination instead.
           (if (non-empty-string? (node-pending-parent))
               (node-repair-parent-handshake!)
               (announce-node-parent!)))
          ((= count 3)
           (ma-send! (canonical-actor (msg-from msg))
                     (list :parent-report
                           (canonical-actor (self))
                           (node-parent)
                           (arg-at-or-false args 1)
                           (arg-at-or-false args 2))))
          (else #f))))

; A parent may ask a child to reannounce its authoritative ctx during a
; human-controlled container roll call. The response uses the ordinary
; :parent/:child handshake, so the parent keeps one authoritative children map.
;
; While a parent change is in flight the committed parent has already handed us
; over (a room removes a walker before its :enter), so answering its roll-call
; would resurrect us there. Stay silent; the pending move decides where we land.
(define (handle-node-roll-call-child! args msg)
  (cond ((not (null? args))
         (reply-error msg "usage: :roll-call-child"))
        ((not (node-caller-is-parent? msg))
         (reply-error msg "roll-call-child must be requested by current parent"))
        ((node-parent-change-blocked?)
         #f)
        (else
         (begin
           (announce-node-parent!)
           (reply-ok msg)))))

; Open repair / check-in verb: a node re-announces its current parent ctx to
; its parent. This is intentionally idempotent and side-effect-light: no owner
; or transfer state changes, only a self-healing parent handshake.
(define (handle-node-phone-home! args msg)
  (cond ((not (null? args))
         (reply-error msg "usage: :phone-home"))
        (else
         (begin
           ; Same repair as the automatic path: a phone-home that lands while
           ; a move is still pending must not re-announce to the room we left.
           (node-repair-parent-handshake!)
           (reply-ok msg)))))

(define (children-map)
  (prop-map "children"))

(define (set-children-map! children)
  (set-prop-map! "children" children))

(define (child-ctx-valid? ctx)
  (and (actor-ctx-shape? ctx)
       (is-did-url? (ctx-text ctx "actor"))
       (is-did-url? (ctx-text ctx "parent"))))

(define (child-ctx-self-authentic? ctx msg)
  (and (child-ctx-valid? ctx)
       (ctx-sender-valid? ctx msg)))

; A terminating child (e.g. recycle) has no real new parent to report, so its
; announcement carries an explicitly empty "parent" rather than a DID-URL.
; A child held by a bare avatar DID now reports that bare DID as its parent
; (itself a valid DID-URL), so it is admitted via child-ctx-valid? and the
; parent!=self branch below rather than this departure path.
(define (child-departure-ctx? ctx)
  (and (map? ctx)
       (is-did-url? (ctx-text ctx "actor"))
       ; Empty parent = recycled.
       (not (is-did-url? (ctx-text ctx "parent")))
       (non-empty-string? (ctx-text ctx "name"))
       (non-empty-string? (ctx-text ctx "nick"))
       (non-empty-string? (ctx-text ctx "description"))))

(define (child-ctx-self-authentic-departure? ctx msg)
  (and (child-departure-ctx? ctx)
       (ctx-sender-valid? ctx msg)))

(define (child-ctx-parent-is-self? ctx)
  (same-actor? (ctx-text ctx "parent") (self)))

(define (node-room-ctx? ctx)
  (or (equal? (ctx-text ctx "kind") "room")
      (equal? (ctx-text ctx "protocol") "/ma/room/0.0.1")))

(define (node-root?)
  (same-actor? (self) (root)))

(define (node-child-admissible? ctx)
  (and (not (same-actor? (ctx-text ctx "actor") (self)))
       (or (not (node-room-ctx? ctx)) (node-root?))))

(define (node-orphanable-child-ctx? ctx)
  (member-string? (ctx-text ctx "kind")
                  '("thing" "agent" "container" "trigger")))

(define (node-root-orphan-ctx? ctx msg)
  (let ((actor (ctx-text ctx "actor"))
        (orphan-root (ctx-text ctx "parent")))
    (and (map? ctx)
         (is-did-url? actor)
         (is-did-url? orphan-root)
         (equal? (ctx-text ctx "kind") "orphan")
         (equal? (ctx-text ctx "protocol") "/ma/orphan/0.0.1")
         (non-empty-string? (ctx-text ctx "name"))
         (non-empty-string? (ctx-text ctx "nick"))
         (non-empty-string? (ctx-text ctx "description"))
         (same-actor? orphan-root (string-append (actor-runtime actor) "#root"))
         (same-actor? (msg-from msg) orphan-root))))

    (define (node-child-admission-error ctx msg) #f)
    (define (node-children-changed!) #f)
    (define (node-child-departed! ctx) #f)
    (define (node-parent-committed!) #f)
    (define (node-confirmation-stale? ctx) #f)
    (define (node-children-query-error msg) #f)
    (define (node-children-query-authorised? msg) (owner-authorised? msg))
    (define (node-children-query-text) (children-text))

; "max-children" is a plain prop, defaulting to 20 when unset or unparseable.
(define (node-max-children)
  (let* ((value (get-prop "max-children"))
         (parsed (if (non-empty-string? value) (string->number value) #f)))
    (if (number? parsed) parsed 20)))

(define (node-children-count)
  (list-length (child-ctxs)))

; Overridable per kind (ma-lambda-ma-v1.md §7's "local policy reason", e.g. a
; room enforcing an occupancy limit); default is the generic max-children cap.
(define (node-forge-admission-error ctx msg)
  (if (>= (node-children-count) (node-max-children))
      "forge refused: max-children limit reached"
      #f))

(define (remember-child! ctx)
  (set-children-map!
    (map-set (children-map)
             (canonical-actor (ctx-text ctx "actor"))
             ctx))
  (roll-call-note-child! ctx))

(define (roll-call-active?)
  (equal? (get-prop "roll-call-active") "true"))

(define (roll-call-authorised? msg)
  (or (owner-caller? msg) (node-caller-is-parent? msg)))

; Shadow children map, filled only while a roll-call is active. `end` swaps it
; in wholesale, so an absent child is simply one that never reappeared.
(define (roll-call-children)
  (prop-map "roll-call-children"))

(define (set-roll-call-children! children)
  (set-prop-map! "roll-call-children" children))

(define (map-empty? m)
  (null? (map-keys m)))

(define (roll-call-answered? actor)
  (map-has-key? (roll-call-children) (canonical-actor actor)))

(define (roll-call-status-text)
  (let loop ((entries (map->alist (children-map))) (lines ""))
    (if (null? entries)
        lines
        (let* ((ctx (cdr (car entries)))
               (actor (ctx-text ctx "actor"))
               (label (if (non-empty-string? (ctx-text ctx "name"))
                          (ctx-text ctx "name")
                          actor)))
          (loop (cdr entries)
                (string-append lines
                               (if (equal? lines "") "" "\n")
                               label ": "
                               (if (roll-call-answered? actor) "#t" "#f")))))))

(define (roll-call-note-child! ctx)
  (let ((actor (ctx-text ctx "actor")))
    (if (and (roll-call-active?) (non-empty-string? actor))
        (set-roll-call-children!
          (map-set (roll-call-children) (canonical-actor actor) ctx))
        #f)))

(define (roll-call-forget-child! actor)
  (if (roll-call-active?)
      (set-roll-call-children!
        (map-delete (roll-call-children) (canonical-actor actor)))
      #f))

(define (roll-call-clear!)
  (begin
    (set-prop! "roll-call-children" (make-map))
    (set-prop! "roll-call-active" "")
    (ma-save-state!)))

(define (roll-call-begin! msg seconds)
  (if (roll-call-active?)
      (reply-error msg "roll-call already active")
      (begin
        (set-roll-call-children! (make-map))
        (set-prop! "roll-call-active" "true")
        (ma-save-state!)
        (let send ((children (map-values (children-map))))
          (if (null? children)
              (begin
                (if (and (number? seconds) (> seconds 0))
                    (roll-call-schedule-end! seconds)
                    #f)
                (reply-ok-with msg "roll-call begun"))
              (begin
                (ma-send! (canonical-actor (ctx-text (car children) "actor"))
                          (list :roll-call-child))
                (send (cdr children))))))))

(define (roll-call-schedule-end! seconds)
  (ma-send! (scheduler-url)
            (list "roll-call-end" :in (string-append (number->string seconds) "s") (list :roll-call "end"))))

(define (roll-call-end! msg)
  (cond ((not (roll-call-active?))
         (reply-error msg "no roll-call active"))
        ; Nobody answered at all: a transport failure, not an empty node.
        ; Keep the live tree rather than swap in an empty one.
        ((and (map-empty? (roll-call-children))
              (not (map-empty? (children-map))))
         (begin
           (roll-call-clear!)
           (reply-ok-with msg "roll-call ended: no answers, children kept")))
        (else
         (begin
           (set-children-map! (roll-call-children))
           (roll-call-clear!)
           (node-children-changed!)
           (reply-ok-with msg "roll-call ended")))))

(define (forget-child! actor)
  (set-children-map!
    (map-delete (children-map) (canonical-actor actor)))
  (roll-call-forget-child! actor))

(define (child-ctx actor)
  (map-ref (children-map) (canonical-actor actor) #f))

(define (child-ctxs)
  (map-values (children-map)))

(define (child-ctxs-by-kind kind)
  (let loop ((ctxs (child-ctxs)) (acc '()))
    (cond ((null? ctxs) (reverse acc))
          ((equal? (ctx-text (car ctxs) "kind") kind)
           (loop (cdr ctxs) (cons (car ctxs) acc)))
          (else
           (loop (cdr ctxs) acc)))))

(define (child-label ctx)
  (let ((nick (ctx-text ctx "nick"))
        (name (ctx-text ctx "name"))
        (actor (ctx-text ctx "actor")))
    (cond ((non-empty-string? nick) nick)
          ((non-empty-string? name) name)
          (else actor))))

(define (child-line entry)
  (string-append (child-label (cdr entry))
                 " = "
                 (canonical-actor (car entry))))

(define (actor-entry-lines xs)
  (cond ((null? xs) "")
        ((null? (cdr xs)) (car xs))
        (else (string-append (car xs) "\n" (actor-entry-lines (cdr xs))))))

(define (child-lines entries)
  (if (null? entries)
      '()
      (cons (child-line (car entries)) (child-lines (cdr entries)))))

(define (children-text)
  (let ((lines (child-lines (map->alist (children-map)))))
    (if (null? lines)
        "Children: none."
        (string-append "Children:\n" (actor-entry-lines lines)))))

(define (child-token-text-matches? token text)
  (and (non-empty-string? token)
       (non-empty-string? text)
       (equal? (string-downcase token) (string-downcase text))))

(define (child-token-matches? token ctx)
  (and (non-empty-string? token)
       (or (same-actor? token (ctx-text ctx "actor"))
           (child-token-text-matches? token (child-label ctx))
           (child-token-text-matches? token (ctx-text ctx "name"))
           (child-token-text-matches? token (ctx-text ctx "nick")))))

(define (child-ref token)
  (if (is-did-url? token)
      (if (child-ctx token) (canonical-actor token) #f)
      (let loop ((entries (map->alist (children-map))))
        (cond ((null? entries) #f)
              ((child-token-matches? token (cdr (car entries)))
               (canonical-actor (car (car entries))))
              (else (loop (cdr entries)))))))

(define (handle-stale-parent-drop did rest msg)
  (if (or (null? rest)
          (null? (cdr rest))
          (not (null? (cdr (cdr rest)))))
      #f
      (let ((target-parent (car rest))
            (ctx (car (cdr rest)))
            (caller (msg-from msg)))
        (if (and (node-owner-did? did)
                 (node-valid-parent-ref? target-parent)
                 (node-valid-transfer-ctx? ctx)
                 (same-actor? (ctx-text ctx "actor") (self))
                 (same-actor? (ctx-text ctx "parent") caller)
                 (same-actor? target-parent (node-parent))
                 (not (same-actor? caller (node-parent))))
            (begin
              (ma-send! (canonical-actor caller) (list :parent (node-ctx)))
              (propose-node-parent! target-parent)
              (reply-ok-with msg "drop requested")
              #t)
            #f))))

; Shared body for the single :set-parent trigger (thing/container/agent):
; propose self to a new parent. Sent directly to the actor being relocated,
; never relayed by a third party — the caller must already be authorised.
; Parenting is not ownership: node-transfer-caller-authorised? is the only
; authority gate here (current parent, orphan-owner recovery, owner
; delegation, or unowned). Whoever currently holds/carries a thing may
; relocate it regardless of who node-owner says owns it — you can carry (and
; drop) another's property; ownership only matters for :claim/:lock/:owner.
(define (handle-node-set-parent! args msg)
  (let ((did (node-effective-did args msg))
        (rest (node-effective-args args msg)))
    (cond ((node-fixed?)
           (reply-error msg "fixed node cannot be moved"))
          ((handle-stale-parent-drop did rest msg) #t)
          ((not (node-transfer-caller-authorised? did msg))
           (reply-error msg "set-parent must be requested by current parent"))
          ((null? rest)
           (reply-error msg "usage: :set-parent <target-parent-did-url> [ctx-map]"))
          ((not (node-valid-parent-ref? (car rest)))
           (reply-error msg "set-parent requires target parent as DID-URL"))
          ((and (not (null? (cdr rest))) (not (null? (cdr (cdr rest)))))
           (reply-error msg "set-parent accepts at most one optional ctx-map"))
          ((and (not (null? (cdr rest))) (not (node-valid-transfer-ctx? (car (cdr rest)))))
           (reply-error msg "ctx-map must include non-empty parent, kind, protocol, name, nick, description"))
          (else
           (begin
             (propose-node-parent! (car rest))
             (reply-ok-with msg "set-parent requested"))))))

; :hold implicitly targets the caller (a bare avatar DID, msg-from) as new
; parent - unlike :set-parent, no argument is accepted at all. This is the
; wire verb a client's `hold`/`take`/`take-from` send (ma-operator's
; inbox_poll.rs replies :child to confirm the resulting unsolicited
; :parent proposal). Shared body lives in node.ma; registered by thing.ma/
; container.ma/agent.ma only — rooms are not holdable.
;
; Ownership plays no part here at all: anyone (or anything) present in the
; same room may hold any item regardless of who owns it, and holding never
; assigns or changes ownership as a side effect. Ownership is set only by
; the explicit :claim verb (handle-node-claim!).
(define (handle-node-hold! args msg)
  (let ((did (msg-from msg)))
    (cond ((not (null? args))
           (reply-error msg "usage: :hold"))
          ((not (is-did-url? did))
           (reply-error msg "hold requires a DID-URL caller"))
          ((node-fixed?)
           (reply-error msg "fixed node cannot be held"))
          ((not (node-same-room-as-parent? did))
           (begin
             (announce-node-parent!)
             (reply-error msg "hold refused: not in the same room, try again")))
          (else
           (begin
             (propose-node-hold! did)
             (reply-ok-with msg "hold requested"))))))

(define (generate-transfer-id)
  (string-append (number->string (ma-random 9223372036854775807))
                 "-"
                 (number->string (ma-random 9223372036854775807))))

; Avatar-initiated item move into a container (`keep`, `put <item> in
; <container>`). Two callers: avatar/parent initiates (auth-gated, sends
; :put-request to root, replies with a transfer id), then root → this-as-item
; drives propose-node-parent! to the target container. Identical for
; thing/agent/trigger; shared once here instead of duplicated per kind file.
(define (handle-node-put-request! args msg)
  (if (and (not (null? args)) (map? (car args)))
      (begin (propose-node-parent! (map-ref (car args) "container" ""))
             (reply-ok msg))
      (reply-error msg "usage: :put <put-ctx>")))

(define (handle-node-put-initiate! caller rest msg)
  (cond ((not (node-transfer-caller-authorised? caller msg))
         (reply-error msg "not authorised to put this item"))
        ((null? rest)
         (reply-error msg "usage: :put <container-did-url>"))
        ((not (is-did-url? (car rest)))
         (reply-error msg ":put requires a container DID-URL"))
        (else
         (let* ((container (canonical-actor (car rest)))
                (id (generate-transfer-id))
                (put-ctx (make-map "action" "put"
                                   "id" id
                                   "requestor" caller
                                   "item" (canonical-actor (self))
                                   "container" container)))
           (ma-send! (root) (list :put-request put-ctx))
           (reply-ok-with msg id)))))

(define (handle-node-put! args msg)
  (cond ((node-fixed?)
         (reply-error msg "fixed node cannot be moved"))
        ((node-caller-is-local-root? msg)
         (handle-node-put-request! args msg))
        (else
         (handle-node-put-initiate! (node-effective-did args msg)
                                    (node-effective-args args msg)
                                    msg))))

; Root relays :take <take-ctx> when this node is itself the item being taken
; out of a container (take-relay-authorised? in node.ma keeps it cross-runtime
; safe). The requestor is a bare avatar DID, so hold-admissibility applies.
(define (handle-node-take-relay! args msg)
  (when (and (not (node-fixed?))
             (not (null? args))
             (map? (car args))
             (take-relay-authorised? (car args) msg))
    (propose-node-hold! (map-ref (car args) "requestor" ""))))

(define (node-remove-child! actor ctx notify-departure?)
  (if (and notify-departure? (child-ctx actor))
      (node-child-departed! ctx)
      #f)
  (forget-child! actor)
  (node-children-changed!))

(define (handle-parent-departure! ctx msg)
  (if (not (child-ctx-self-authentic-departure? ctx msg))
      (reply-error msg "parent ctx actor must match sender")
      (begin
        (node-remove-child! (ctx-text ctx "actor") ctx #t)
        (reply-ok msg))))

(define (handle-root-orphan-child! ctx msg)
  (let ((existing (child-ctx (ctx-text ctx "actor"))))
    (cond ((not existing)
           (reply-ok msg))
          ((not (node-orphanable-child-ctx? existing))
           (reply-error msg "root may orphan only thing, agent, container, or trigger children"))
          (else
           (node-remove-child! (ctx-text ctx "actor") ctx #f)
           (reply-ok msg)))))

(define (handle-node-parent args msg)
  (cond ((null? args)
         (reply-ok-with msg (node-parent-text)))
        ((not (null? (cdr args)))
         (reply-error msg "usage: :parent [ctx]"))
        ((child-departure-ctx? (car args))
         (handle-parent-departure! (car args) msg))
        ((node-root-orphan-ctx? (car args) msg)
         (handle-root-orphan-child! (car args) msg))
        ((not (child-ctx-valid? (car args)))
         (reply-error msg "parent ctx must include actor, parent, kind, protocol, name, nick, description"))
        ((not (child-ctx-self-authentic? (car args) msg))
         (reply-error msg "parent ctx actor must match sender"))
        ((node-child-admission-error (car args) msg)
         (reply-error msg (node-child-admission-error (car args) msg)))
        ((not (node-child-admissible? (car args)))
         (reply-error msg "parent ctx is not admissible"))
        ((not (child-ctx-parent-is-self? (car args)))
         (begin
           (node-remove-child! (ctx-text (car args) "actor") (car args) #t)
           (reply-ok msg)))
        (else
         (begin
           (remember-child! (car args))
           (ma-send! (canonical-actor (ctx-text (car args) "actor"))
                     (list :child (child-ack-ctx (car args))))
           (node-children-changed!)
           (reply-ok msg)))))

(define (handle-node-parent? args msg)
  (if (null? args)
      (reply-ok-with msg (node-parent-text))
      (reply-error msg "usage: :parent?")))

(define (handle-node-where? args msg)
  (if (null? args)
      (reply-ok-with msg (node-parent-text))
      (reply-error msg "usage: :where?")))

(define (handle-node-children? args msg)
  (cond ((not (null? args))
         (reply-error msg "usage: :children?"))
        ((not (owner-authorised? msg))
         (reply-error msg "only owner may inspect children"))
        (else
         (reply-ok-with msg (children-map)))))

(define (orphan-node-child! args msg)
  (cond ((or (null? args) (not (null? (cdr args))))
         "usage: :orphan <actor>")
        ((not (is-did-url? (car args)))
         "orphan actor must be a DID-URL")
        ((not (owner-authorised? msg))
         "only owner may orphan a child")
        (else
         (let ((existing (child-ctx (car args))))
           (cond ((not existing)
                  :missing)
                 ((not (node-orphanable-child-ctx? existing))
                  "only thing, agent, or container children may be orphaned")
                 (else
                  (begin
                    (forget-child! (car args))
                    (node-children-changed!)
                    :orphaned)))))))

(define (handle-node-orphan! args msg)
  (let ((result (orphan-node-child! args msg)))
    (if (or (equal? result :missing)
            (equal? result :orphaned))
        (reply-ok msg)
        (reply-error msg result))))

(define (handle-node-root-orphan! args msg)
  (cond ((not (= (list-length args) 2))
         (reply-error msg "usage: :orphan-root <owner> <old-parent>"))
        ((not (same-actor? (msg-from msg) (root)))
         (reply-error msg "only root may request orphan adoption"))
        ((not (node-orphanable-child-ctx? (node-ctx)))
         (reply-error msg "only thing, agent, or container may be orphaned"))
        ((not (node-owner-ref-authorised? (car args)))
         (reply-error msg "only owner may orphan this actor"))
        ((not (is-did-url? (car (cdr args))))
         (reply-error msg "orphan parent must be a DID-URL"))
        ((not (same-actor? (node-parent) (car (cdr args))))
         (reply-error msg "orphan parent does not match actor parent"))
        (else
         (begin
           (propose-node-parent! (root))
           (reply-ok msg)))))

(define (node-child-commit-valid? ctx commit msg) #f)

(define (node-confirmation-valid? ctx msg)
  (let ((target-parent (ctx-text ctx "parent"))
        (pending (node-pending-parent)))
    (and (actor-ctx-shape? ctx)
         (same-actor? (ctx-text ctx "actor") (self))
         (same-actor? (msg-from msg) target-parent)
         (or (node-parent-admissible? target-parent)
             (node-hold-admissible? target-parent))
         ; Must match the pending parent set by propose-node-parent!/hold!.
         ; Guards against stale :child from a previous parent's broadcast.
         (non-empty-string? pending)
         (same-actor? target-parent pending))))

(define (commit-node-parent! ctx)
  (let ((old-parent (node-parent))
        (new-parent (canonical-actor (ctx-text ctx "parent"))))
    (begin
      (set-node-pending-parent! "")
      (apply-node-parent-ctx! ctx)
      (set-node-parent! new-parent)
      (sync-node-here-to-parent!)
      (node-parent-committed!)
      ; New parent already knows from the :child exchange — only notify old parent.
      (if (and (non-empty-string? old-parent)
               (not (same-actor? old-parent new-parent)))
          (ma-send! old-parent (list :parent (node-ctx)))
          #f))))

(define (handle-node-child-query! msg)
  (let ((error (node-children-query-error msg)))
    (cond (error
           (reply-error msg error))
          ((node-children-query-authorised? msg)
           (reply-ok-with msg (node-children-query-text)))
          (else
           (reply-error msg "only owner may list children")))))

(define (handle-node-child-traversal! ctx commit msg)
  (if (node-child-commit-valid? ctx commit msg)
      (begin
        (commit-node-parent! ctx)
        (node-confirm-parent!)
        (reply-ok msg))
      (reply-error msg "child ctx must carry a valid traversal commit")))

(define (handle-node-child-refresh! ctx msg)
  (if (not (same-actor? (ctx-text ctx "actor") (self)))
      (reply-error msg "child ctx actor must match self")
      (begin
        (apply-node-parent-ctx! (map-delete ctx "parent-ctx"))
        (set-parent-ctx! ctx)
        (sync-node-here-to-parent!)
        (if (same-actor? (msg-from msg) (node-parent))
            (node-confirm-parent!)
            #f)
        (reply-ok msg))))

(define (handle-node-child-commit! ctx msg)
  (cond ((not (node-confirmation-valid? ctx msg))
         (reply-error msg "child ctx must name self and come from target parent"))
        ((node-confirmation-stale? ctx)
         (node-confirm-parent!)
         (reply-ok msg))
        (else
         (commit-node-parent! ctx)
         (node-confirm-parent!)
         (reply-ok msg))))

(define (handle-node-child args msg)
  (cond ((null? args)
         (handle-node-child-query! msg))
        ((and (pair? args) (pair? (cdr args)) (null? (cdr (cdr args))))
         (handle-node-child-traversal! (car args) (car (cdr args)) msg))
        ((not (null? (cdr args)))
         (reply-error msg "usage: :child [ctx]"))
        ; Refresh: current parent updates our ctx without changing the relationship.
        ; No pending-parent needed — the sender is already our committed parent.
        ((same-actor? (node-parent) (ctx-text (car args) "parent"))
         (handle-node-child-refresh! (car args) msg))
        (else
         (handle-node-child-commit! (car args) msg))))

; ── COSE traversal statements ─────────────────────────────────────────────
; The host sign primitive signs the CBOR encoding of a Scheme value with this
; entity's #sign key and sets the issuer to its DID-URL. verify returns
; {issuer, data}; data is the CBOR payload bytes.

(define (verified-statement outer)
  (if (not (map? outer))
      #f
      (let ((data (map-ref outer "data" #f))
            (issuer (map-ref outer "issuer" #f)))
        (if (not (and (bytes? data) (non-empty-string? issuer)))
            #f
            (let ((payload (cbor-decode data)))
              (if (map? payload)
                  (make-map "issuer" issuer "payload" payload)
                  #f))))))

(define (signed-statement signed)
  (if (bytes? signed)
      (verified-statement (verify signed))
      #f))

(define (statement-issuer statement)
  (if (map? statement) (map-ref statement "issuer" #f) #f))

(define (statement-payload statement)
  (if (map? statement) (map-ref statement "payload" #f) #f))

; Statement payload access is #f-safe: an unparsed or malformed statement
; (which is #f) yields the same #f default as a missing key.
(define (statement-value statement key)
  (let ((p (statement-payload statement)))
    (if (map? p) (map-ref p key #f) #f)))

(define (statement-text statement key)
  (let ((value (statement-value statement key)))
    (if (string? value) value #f)))

(define (statement-int statement key)
  (let ((value (statement-value statement key)))
    (if (number? value) value #f)))

(define (statement-bytes statement key)
  (let ((value (statement-value statement key)))
    (if (bytes? value) value #f)))

(define (statement-map statement key)
  (let ((value (statement-value statement key)))
    (if (map? value) value #f)))

(define (traversal-now msg)
  (let ((value (msg-created-at msg)))
    (if (number? value) value 0)))

(define (traversal-fresh? expires now)
  (and (number? expires) (> expires now)))

(define (traversal-id)
  (string-append (number->string (ma-random 9223372036854775807))
                 "-"
                 (number->string (ma-random 9223372036854775807))))

(define (statement-matching signed predicate)
  (let ((statement (signed-statement signed)))
    (if (and (map? statement)
             (predicate statement (statement-payload statement)))
        statement
        #f)))

(define (traverse-intent-statement signed)
  (statement-matching signed
    (lambda (statement p)
      (and (equal? (statement-issuer statement) (ctx-text p "did"))
           (equal? (ctx-text p "intent") "traverse")
           (is-did-url? (ctx-text p "did"))
           (is-did-url? (ctx-text p "passage"))
           (non-empty-string? (ctx-text p "traverseId"))
           (number? (map-ref p "expiresAt" #f))))))

(define (traverse-attestation-statement signed)
  (statement-matching signed
    (lambda (statement p)
      (and (equal? (statement-issuer statement) (ctx-text p "location"))
           (is-did-url? (ctx-text p "location"))
           (map? (map-ref p "child" #f))
           (bytes? (map-ref p "intent" #f))))))

(define (traverse-user-ctx-statement signed)
  (statement-matching signed
    (lambda (statement p)
      (and (is-did-url? (statement-issuer statement))
           (is-did-url? (ctx-text p "subject"))
           (is-did-url? (ctx-text p "location"))
           (map? (map-ref p "child" #f))
           (map? (map-ref p "attributes" #f))
           (bytes? (map-ref p "intent" #f))
           (number? (map-ref p "expiresAt" #f))))))

(define (traverse-approval-statement signed)
  (statement-matching signed
    (lambda (statement p)
      (let ((att (map-ref p "attestation" #f))
            (usr (map-ref p "user" #f)))
        (and (is-did-url? (ctx-text p "destination"))
             (number? (map-ref p "expiresAt" #f))
             (or (bytes? att) (bytes? usr))
             (not (and (bytes? att) (bytes? usr))))))))

(define (traverse-redirect-statement signed)
  (statement-matching signed
    (lambda (statement p)
      (and (equal? (ctx-text p "redirect") "traverse")
           (bytes? (map-ref p "approval" #f))
           (is-did-url? (ctx-text p "destination"))
           (number? (map-ref p "expiresAt" #f))))))

(define (traverse-commit-statement signed)
  (statement-matching signed
    (lambda (statement p)
      (and (equal? (ctx-text p "commit") "traverse")
           (bytes? (map-ref p "approval" #f))
           (map? (map-ref p "ctx" #f))
           (number? (map-ref p "committedAt" #f))))))

; An approval carries exactly one proof: a house's user ctx or the source
; room's attestation. Return the verified proof statement, or #f.
(define (approval-proof approval)
  (let ((p (statement-payload approval)))
    (if (map? p)
        (let ((user (map-ref p "user" #f)))
          (if (bytes? user)
              (traverse-user-ctx-statement user)
              (traverse-attestation-statement (map-ref p "attestation" #f))))
        #f)))

; The verified traveller intent embedded in a proof (an attestation or a
; house's user ctx), or #f.
(define (proof-intent proof)
  (let ((intent-bytes (statement-bytes proof "intent")))
    (if (bytes? intent-bytes)
        (traverse-intent-statement intent-bytes)
        #f)))

; Proof checks shared by any room that accepts a passage approval. Each
; returns #f when the proof is usable, else an error text.
(define (attestation-proof-error proof intent-p)
  (let ((source (ctx-text intent-p "source")))
    (cond ((not (map? proof))
           "approval proof is invalid")
          ((not (equal? (statement-issuer proof) source))
           "attestation was not signed by the source room")
          ((not (equal? (statement-text proof "location") source))
           "attestation location is not the intent source")
          (else #f))))

(define (user-ctx-proof-error proof intent-p now expected-location)
  (cond ((not (map? proof))
         "approval proof is invalid")
        ((not (traversal-fresh? (statement-int proof "expiresAt") now))
         "user ctx has expired")
        ((not (equal? (statement-text proof "subject") (ctx-text intent-p "did")))
         "user ctx subject is not the traveller")
        ((not (is-did-url? (statement-text proof "location")))
         "user ctx has no location")
        ((and expected-location
              (not (equal? (statement-text proof "location") expected-location)))
         "user ctx location is not this room")
        (else #f)))

(define (traverse-house)
  (let ((ctx (stored-runtime-ctx)))
    (if (map? ctx) (ctx-text ctx "house") "")))

; The house named by an attestation, else the runtime's configured house.
(define (traversal-house statement)
  (let ((house (statement-text statement "house")))
    (if (non-empty-string? house) house (traverse-house))))

(define (next-child-rev actor)
  (+ 1 (let ((ctx (child-ctx actor)))
         (if (and (map? ctx) (number? (map-ref ctx "rev" #f)))
             (map-ref ctx "rev" #f)
             0))))

(define presentation-keys
  (list "name" "nick" "description" "visible" "colour" "color" "icon" "image"))

(define (presentation-key? key)
  (member-string? key presentation-keys))

(define (copy-presentation base source)
  (let loop ((entries (map->alist (if (map? source) source (make-map)))) (out base))
    (if (null? entries)
        out
        (let ((key (car (car entries)))
              (value (cdr (car entries))))
          (if (presentation-key? key)
              (loop (cdr entries) (map-set out key value))
              (loop (cdr entries) out))))))

(define (traversal-child-ctx intent-p proof-p user-p)
  (let* ((did (ctx-text intent-p "did"))
         (proof-child (if (map? proof-p) (map-ref proof-p "child" #f) #f))
         (kind (let ((k (ctx-text proof-child "kind")))
                 (if (non-empty-string? k) k "h00man")))
         (protocol (let ((p (ctx-text proof-child "protocol")))
                     (if (non-empty-string? p) p "/ma/agent/0.0.1")))
         (base (make-map "actor" did
                         "did" did
                         "parent" (canonical-actor (self))
                         "kind" kind
                         "protocol" protocol
                         "rev" (next-child-rev did)))
         (with-proof (copy-presentation base proof-child))
         (with-user (if (map? user-p)
                        (copy-presentation
                          (copy-presentation with-proof (map-ref user-p "child" #f))
                          (map-ref user-p "attributes" #f))
                        with-proof))
         (name (ctx-text intent-p "name"))
         (nick (ctx-text intent-p "nick")))
    (let* ((out (if (non-empty-string? name) (map-set with-user "name" name) with-user))
           (out (if (non-empty-string? nick) (map-set out "nick" nick) out)))
      out)))

(define (report-house-ctx! ctx commit)
  (let ((house (traverse-house)))
    (if (non-empty-string? house)
        (ma-send! (canonical-actor house)
                  (if (bytes? commit)
                      (list :did-ctx ctx commit)
                      (list :did-ctx ctx)))
        #f)))

; ── Room event hook ────────────────────────────────────────────────────────
; Rooms broadcast world events to every child as [:event, <name>, <args…>].
; Every node kind receives them by default and may react by overriding this
; hook; the base implementation is a no-op. `args` holds the payload after
; the event name, so [:event, :say, ctx, text] calls
; (node-on-event :say (list ctx text) msg).
(define (node-on-event event args msg) #f)

(set-internal-rpc-method! :event
  (lambda (args msg)
    (node-on-event (arg-at-or-false args 0)
                   (if (pair? args) (cdr args) '())
                   msg)))

(set-meta-method! :parent handle-node-parent)
(set-rpc-method! :parent? handle-node-parent?)
(set-rpc-method! :children? handle-node-children?)
(set-meta-method! :child handle-node-child)
(set-internal-rpc-method! :roll-call-child handle-node-roll-call-child!)
(set-internal-rpc-method! :phone-home handle-node-phone-home!)
(set-internal-rpc-method! :orphan-root handle-node-root-orphan!)
(set-rpc-method! :prop handle-node-prop!)
; Standard read-only node getters required by the /ma/node/0.0.1 base
; protocol (ma-node-v1): name, nick, and description, with node-kind defaults
; for missing values.
(set-rpc-method! :name? (lambda (args msg) (reply-ok-with msg (node-name))))
(set-rpc-method! :nick? (lambda (args msg) (reply-ok-with msg (node-nick))))
(set-rpc-method! :description? (lambda (args msg) (reply-ok-with msg (node-description))))
; The timed end arrives from the runtime scheduler, which dispatches as
; <runtime>#scheduler rather than as this node, so it needs its own clause.
(define (roll-call-end-caller-authorised? msg)
  (or (same-actor? (msg-from msg) (self))
      (same-actor? (msg-from msg) (scheduler-url))))

(define (roll-call-arguments-valid? args)
  (or (null? args)
      (and (equal? (car args) "end")
           (null? (cdr args)))
      (and (equal? (car args) "begin")
           (or (null? (cdr args))
               (and (null? (cdr (cdr args)))
                    (let ((n (arg-at-or-false args 1)))
                      (or (number? n)
                          (and (string? n) (number? (string->number n))))))))))

(define (roll-call-caller-authorised? args msg)
  (or (roll-call-authorised? msg)
      (and (not (null? args))
           (equal? (car args) "end")
           (roll-call-end-caller-authorised? msg))))

(define (handle-node-roll-call! args msg)
  (cond ((not (roll-call-caller-authorised? args msg))
         (reply-error msg "only owner or current parent may roll-call"))
        ((not (roll-call-arguments-valid? args))
         (reply-error msg "usage: :roll-call [begin [seconds]|end]"))
        ((and (null? args) (not (roll-call-active?)))
         (reply-error msg "no roll-call active"))
        ((null? args)
         (reply-ok-with msg (roll-call-status-text)))
        ((equal? (car args) "begin")
         (let ((secs (arg-at-or-false args 1)))
           (roll-call-begin! msg (if (string? secs) (string->number secs) secs))))
        (else (roll-call-end! msg))))
(set-rpc-method! :roll-call handle-node-roll-call!)

; ma-lambda-ma-v1.md §7: forge ctx MUST have kind/name, MUST NOT carry an
; owner or caller-supplied init — owner is always msg-from, and parent is
; msg-from too: a forged entity is born into its forger's hand, never into a
; container. Its genesis therefore proposes itself straight to the forger
; (announce-node-parent! at the end of init), so the forger's client holds it
; without any container admission in the picture. The new child is born
; co-located with its forger: its "here" is the forger's own location.
(define (forge-ctx-valid? ctx)
  (and (map? ctx)
       (non-empty-string? (ctx-text ctx "kind"))
       (non-empty-string? (ctx-text ctx "name"))
       (not (is-did-url? (ctx-text ctx "name")))))

(define (forge-init name owner-did here)
  (string-append
    "(set-init-prop! \"name\" \"" name "\")\n"
    "(set-init-prop! \"owner\" \"" owner-did "\")\n"
    "(set-init-prop! \"parent\" \"" owner-did "\")\n"
    (if (non-empty-string? here)
        (string-append "(set-init-prop! \"here\" \"" here "\")\n")
        "")
    "(announce-node-parent!)\n"
    "(ma-save-state!)\n"))

; New forge entities get a kind-prefixed fragment so `@ma/entities` listings
; group fresh actors by kind (thing-…, container-…, trigger-…) without
; renaming anything already created. The short kind is the protocol's
; penultimate segment: "/ma/thing/0.0.1" -> "thing",
; "/ma/scheme/agent/0.0.1" -> "agent".
(define (kind-short-name protocol)
  (let ((parts (string-split protocol "/")))
    (if (null? (cdr parts))
        protocol
        (list-ref-at parts (- (list-length parts) 2)))))

; 8 random bytes as hex — the same shape the runtime's own fragment
; generator produces. Crypto entropy via ma_random_bytes, never the
; actor-local PRNG.
(define (random-fragment-hex)
  (blake3 (string-append (number->string (ma-random 9223372036854775807))
                         ":"
                         (number->string (ma-random 9223372036854775807))) 8))

(define (handle-node-forge args msg)
  (let ((ctx (if (pair? args) (car args) #f)))
    (cond ((not (forge-ctx-valid? ctx))
           (reply-error msg "usage: :forge <ctx with kind, name>"))
          ((node-forge-admission-error ctx msg)
           (reply-error msg (node-forge-admission-error ctx msg)))
          (else
           (let* ((owner (canonical-actor (msg-from msg)))
                  (behaviour (ctx-text ctx "behaviour"))
                  (here (if (room-node?) (self) (node-here)))
                  (fragment (string-append (kind-short-name (ctx-text ctx "kind"))
                                           "-"
                                           (random-fragment-hex)))
                  (actor (ma-create-actor (ctx-text ctx "kind")
                                          (if (non-empty-string? behaviour) behaviour #f)
                                          (forge-init (ctx-text ctx "name") owner here)
                                          fragment)))
             (reply-ok-with msg actor))))))

