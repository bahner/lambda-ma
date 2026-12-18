; Movable container actor.
; A container behaves like a thing for parent transfer, and keeps its contents as
; child ctx entries while unlocked.

(define CONTAINER_PROTOCOL "/ma/container/0.0.1")

; Persistent state accessors. owner/set-owner!/recovery-secret/set-recovery-secret!/
; recovery-secret/set-recovery-secret!/owner-caller? live in node.ma.
(define (name)
  (prop-value-or "name" "container"))

(define (description)
  (prop-value-or "description" "A small movable container."))

(define (nick)
  (prop-value-or "nick" (name)))

(define (locked-message)
  (let ((text (get-prop "locked-message")))
    (if (non-empty-string? text) text "The container is locked.")))

(define (closed?)
  (equal? (get-prop "closed") "true"))

(define (set-closed! value)
  (set-prop! "closed" (if value "true" "false"))
  (ma-save-state!))

; Normalises a proposing child's "here" the same way node-here normalises our
; own, so a ctx that omits the field (e.g. a not-yet-cascaded actor) reads as
; "" rather than #f and compares equal to our own unset "here".
(define (ctx-here ctx)
  (let ((value (ctx-text ctx "here")))
    (if (non-empty-string? value) value "")))

(define (content-lines entries)
  (cond ((null? entries) '())
        (else (cons (child-line (car entries)) (content-lines (cdr entries))))))

(define (contents-text)
  (let ((lines (content-lines (map->alist (children-map)))))
    (if (null? lines)
        "Contents: none."
        (string-append "Contents:\n" (actor-entry-lines lines)))))

(define (container-ctx-rev)
  (let ((value (get-prop "ctx:rev")))
    (if (number? value) value 0)))

(define (prune-dead-local-children!)
  (let loop ((ctxs (child-ctxs)) (live '()))
    (cond ((null? ctxs) (reverse live))
          ((dead-local-actor? (ctx-text (car ctxs) "actor"))
           (begin
             (forget-child! (ctx-text (car ctxs) "actor"))
             (loop (cdr ctxs) live)))
          (else
           (loop (cdr ctxs) (cons (car ctxs) live))))))

(define (extend-node-ctx ctx)
  (map-set ctx "rev" (container-ctx-rev)))

  (register-ctx-props! (list "ctx:rev" "children"))

(define (node-protocol) CONTAINER_PROTOCOL)
(define (node-kind) "container")
(define (node-name) (name))
(define (node-nick) (nick))
(define (node-description) (description))

(define (container-ctx-for-parent target-parent)
  (node-ctx-for-parent target-parent))

(define (container-ctx)
  (node-ctx))

(define (send-container-ctx!)
  (let ((p (node-parent)))
    (if (equal? p "")
        #f
        (begin
          (set-prop! "ctx:rev" (+ (container-ctx-rev) 1))
          (ma-save-state!)
          (node-repair-parent-handshake!)))))

  (define (ctx-props-changed! keys)
    (if (and (member-string? "ctx:rev" keys)
             (null? (cdr keys)))
        (node-repair-parent-handshake!)
        (send-container-ctx!)))

  (define (node-child-admission-error ctx msg)
    (cond ((or (locked?) (closed?)) (locked-message))
          ((>= (node-children-count) (node-max-children)) "container is full")
          ((not (equal? (ctx-here ctx) (node-here))) "not in the same room")
          (else #f)))

  (define (node-children-changed!) (send-container-ctx!))

  (define (node-parent-committed!)
    (begin
      (set-prop! "ctx:rev" (+ (container-ctx-rev) 1))
      (ma-save-state!)))

  (define (node-confirmation-stale? ctx)
    (let ((confirmed-rev (map-ref ctx "rev" #f)))
      (and (number? confirmed-rev)
           (< confirmed-rev (container-ctx-rev)))))

  (define (node-children-query-error msg)
    (if (or (locked?) (closed?)) (locked-message) #f))

  (define (node-children-query-authorised? msg) #t)
  (define (node-children-query-text) (contents-text))

; Caller and reply helpers.
(define (reply-locked msg)
  (reply-error msg (locked-message)))

(define (container-look-text)
  (string-append
    (name) "\n"
    (description) "\n"
    (if (or (locked?) (closed?)) (locked-message) (contents-text))))

; Public methods.
(set-rpc-method! :about
  (lambda (args msg)
    (reply-ok-with msg
      (node-about-text
        (string-append "\nlocked: " (if (locked?) "true" "false"))))))

(set-rpc-method! :look
  (lambda (args msg)
    (reply-ok-with msg (container-look-text))))

(set-rpc-method! :where? handle-node-where?)

(set-internal-rpc-method! :report-parent handle-node-report-parent!)

(set-rpc-method! :owner handle-node-owner)
(set-rpc-method! :owner? handle-node-owner?)

(set-rpc-method! :locked?
  (lambda (args msg)
    (reply-ok-with msg (if (locked?) "true" "false"))))

(set-rpc-method! :contents?
  (lambda (args msg)
    (if (locked?)
        (reply-locked msg)
        (reply-ok-with msg (prune-dead-local-children!)))))

(define (container-send-put-failure! put-ctx reason)
  (ma-send! (canonical-actor (map-ref put-ctx "requestor" ""))
            (list :put-event
                  (map-set (map-set put-ctx "status" "failed") "reason" reason))))

(define (container-handle-put-from-root! put-ctx msg)
  (let ((self-url (canonical-actor (self))))
    (if (same-actor? self-url (canonical-actor (map-ref put-ctx "item" "")))
        ; Root → this container is the item: drive movement.
        (begin
          (propose-node-parent! (map-ref put-ctx "container" ""))
          (reply-ok msg))
        ; Root → this container is the target: admission check.
        (begin
          (cond ((or (locked?) (closed?))
                 (container-send-put-failure! put-ctx (locked-message)))
                ((>= (node-children-count) (node-max-children))
                 (container-send-put-failure! put-ctx "container is full"))
                (else #f))
          (reply-ok msg)))))

(define (container-put-initiate! caller rest msg)
  (cond ((not (node-transfer-caller-authorised? caller msg))
         (reply-error msg "not authorised to put this container"))
        ((null? rest)
         (reply-error msg "usage: :put <container-did-url>"))
        ((not (is-did-url? (car rest)))
         (reply-error msg ":put requires a container DID-URL"))
        (else
         (let* ((target (canonical-actor (car rest)))
                (id (generate-transfer-id))
                (put-ctx (make-map "action" "put"
                                   "id" id
                                   "requestor" caller
                                   "item" (canonical-actor (self))
                                   "container" target)))
           (ma-send! (root) (list :put-request put-ctx))
           (reply-ok-with msg id)))))

; :put has three callers:
;   1. Avatar/parent → initiate: auth-gated, sends :put-request to root, replies with id.
;   2. Root → this-as-item: drives propose-node-parent! to target container.
;   3. Root → this-as-target: admission check; notifies requestor on refusal.
(define (handle-container-put! args msg)
  (if (node-caller-is-local-root? msg)
      (if (and (not (null? args)) (map? (car args)))
          (container-handle-put-from-root! (car args) msg)
          (reply-error msg "usage: :put <put-ctx>"))
      ; Avatar/parent initiates: validate auth, send :put-request to root.
      (container-put-initiate! (node-effective-did args msg)
                               (node-effective-args args msg)
                               msg)))

(set-rpc-method! :put handle-container-put!)

(define (container-handle-take-relay! take-ctx msg)
  ; Root relays :take <take-ctx> when this container is itself the item
  ; being taken out of another container. Cross-runtime safe: validate
  ; against the containing container's runtime root and that it is our
  ; current parent (take-relay-authorised? in node.ma).
  (if (take-relay-authorised? take-ctx msg)
      (begin
        (propose-node-hold! (map-ref take-ctx "requestor" ""))
        (reply-ok msg))
      (reply-error msg "take ctx not authorised")))

(define (container-take-initiate! args msg)
  ; Avatar initiates a take-from-this-container: lock + child checks, then
  ; forward :take-request to root and reply with an id.
  (cond ((or (locked?) (closed?))
         (reply-locked msg))
        ((null? args)
         (reply-error msg "usage: :take <item-did-url>"))
        ((not (is-did-url? (car args)))
         (reply-error msg ":take requires a DID-URL"))
        ((not (child-ctx (canonical-actor (car args))))
         (reply-error msg "item not in this container"))
        (else
         (let* ((id (generate-transfer-id))
                (take-ctx (make-map "action" "take"
                                    "id" id
                                    "requestor" (msg-from msg)
                                    "item" (canonical-actor (car args))
                                    "container" (canonical-actor (self)))))
           (ma-send! (root) (list :take-request take-ctx))
           (reply-ok-with msg id)))))

; :take has two callers:
;   1. Avatar → initiate take-from-this-container: validates lock and child
;      presence, then forwards :take-request to root and replies with an id.
;   2. Root → this-container-is-the-item: drives propose-node-hold! to the
;      requestor, exactly like thing.ma/agent.ma's item-side :take.
(define (handle-container-take! args msg)
  (if (and (not (null? args)) (map? (car args)))
      (container-handle-take-relay! (car args) msg)
      (container-take-initiate! args msg)))

(set-rpc-method! :take handle-container-take!)

(define (handle-container-lock! args msg)
  (let ((did (node-effective-did args msg))
        (rest (node-effective-args args msg)))
    (cond ((not (node-owner-did? did))
           (reply-error msg "only owner may lock this container"))
          (else
           (if (not (null? rest)) (set-lock-secret! (join-words rest)) #f)
           (set-locked! #t)
           (reply-ok-with msg "locked")))))

(define (handle-container-unlock! args msg)
  (let ((did (node-effective-did args msg))
        (rest (node-effective-args args msg)))
    (cond ((and (not (node-owner-did? did))
                (or (null? rest)
                    (not (equal? (join-words rest) (lock-secret)))))
           (reply-error msg "only owner or lock secret may unlock this container"))
          (else
           (set-locked! #f)
           (reply-ok-with msg "unlocked")))))

(define (handle-container-open! args msg)
  (cond ((not (owner-caller? msg))
         (reply-error msg "only owner may open this container"))
        (else
         (set-closed! #f)
         (reply-ok-with msg "open"))))

(define (handle-container-close! args msg)
  (cond ((not (owner-caller? msg))
         (reply-error msg "only owner may close this container"))
        (else
         (set-closed! #t)
         (reply-ok-with msg "closed"))))

(set-rpc-method! :lock handle-container-lock!)
(set-rpc-method! :unlock handle-container-unlock!)
(set-rpc-method! :open handle-container-open!)
(set-rpc-method! :close handle-container-close!)

(set-rpc-method! :set-recovery-secret handle-node-set-recovery-secret!)

(set-cmd-method! :claim handle-node-claim!)

(set-cmd-method! :orphan handle-node-orphan!)

; Parent-mediated transfer: the container proposes itself to a new parent
; (ma-spec sec 6); direct did calls are deliberately rejected. Shared body
; lives in node.ma as handle-node-set-parent!. Putting things into or taking
; things out of this container is done by addressing the content actor
; itself with :set-parent, discovered beforehand via :contents?.
(set-cmd-method! :set-parent handle-node-set-parent!)

; :hold implicitly targets the caller (msg-from) as new parent - no argument.
; Shared body lives in node.ma as handle-node-hold!.
(set-cmd-method! :hold handle-node-hold!)

(set-cmd-method! :recycle handle-node-recycle!)

(define (on-signal term)
  (cond ((equal? (verb-of term) :start)
         (begin
           (set-node-pending-parent! "")
           (send-container-ctx!)))
        ((equal? (verb-of term) :shutdown)
         (begin
           (node-announce-departure!)
           (ma-save-state!)))
        (else #f)))
