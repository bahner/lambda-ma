; Locked world root actor.
; Root is the hardcoded local trust anchor and publishes dynamic world services.

(define (local-self) (canonical-actor (self)))

(define (root-local-actor? actor)
  (and (is-did-url? actor)
       (equal? (actor-runtime actor) (runtime))))

(define (root-orphanable-ctx? ctx)
  (node-orphanable-child-ctx? ctx))

(define (root-orphan-repair-ctx actor)
  (make-map
    "actor" (canonical-actor actor)
    "kind" "orphan"
    "protocol" "/ma/orphan/0.0.1"
    "parent" (local-self)
    "name" (canonical-actor actor)
    "nick" (canonical-actor actor)
    "description" "An unavailable orphaned actor."))

(define (root-orphan-ctxs)
  (let loop ((ctxs (child-ctxs)) (acc '()))
    (cond ((null? ctxs) (reverse acc))
          ((and (root-orphanable-ctx? (car ctxs))
                (entity-live? (ctx-text (car ctxs) "actor")))
           (loop (cdr ctxs) (cons (car ctxs) acc)))
          (else (loop (cdr ctxs) acc)))))

(define (root-service-ref key)
  (let ((value (ma-get-config-key key)))
    (if (is-did-url? value) value #f)))

(define (root-start-room)
  (let ((value (get-prop "start")))
    (if (is-did-url? value) value #f)))

(define ROOT_SUBSCRIBERS_KEY "subscribers")

(define (root-subscribers)
  (let ((value (get-prop ROOT_SUBSCRIBERS_KEY)))
    (if (map? value) value (make-map))))

(define (remember-root-subscriber! actor)
  (begin
    (set-prop! ROOT_SUBSCRIBERS_KEY
               (map-set (root-subscribers) (canonical-actor actor) #t))
    (ma-save-state!)))

(define (runtime-ctx-base)
  (let ((root-url (root-service-ref "root"))
        (entrance (root-start-room))
        (scheduler (root-service-ref "scheduler")))
    (if (and (equal? root-url (string-append (runtime) "#root"))
             (is-did-url? entrance)
             (or (not scheduler) (is-did-url? scheduler)))
        (let ((base (make-map "runtime" (runtime)
                              "root" root-url
                              "entrance" entrance)))
          (if scheduler (map-set base "scheduler" scheduler) base))
        #f)))

; The revision changes only when the published ctx changes. A consumer that
; already holds this ctx can accept a repeated announcement unchanged.
(define (runtime-ctx)
  (let ((base (runtime-ctx-base)))
    (if (not base)
        #f
        (let ((last (get-prop "runtime-ctx-base"))
              (rev (let ((value (get-prop "runtime-ctx-rev")))
                     (if (number? value) value 0))))
          (if (equal? last base)
              (map-set base "rev" rev)
              (let ((next (+ 1 rev)))
                (set-prop! "runtime-ctx-rev" next)
                (set-prop! "runtime-ctx-base" base)
                (ma-save-state!)
                (map-set base "rev" next)))))))

(set-rpc-method! :ctx?
  (lambda (args msg)
    (if (null? args)
        (let ((ctx (runtime-ctx)))
          (if ctx
              (reply-ok-with msg ctx)
              (reply-error msg "root service ctx is not configured with full DID-URLs")))
        (reply-error msg "usage: :ctx?"))))

; Root is not a place a traveller can be: it has no children, never commits
; presence, and never answers `:ok`. Every entry is redirected to the room in
; root's `start` prop. A runtime with no valid start room refuses rather than
; inventing one.
(set-rpc-method! :enter
  (lambda (args msg)
    (if (or (null? args) (not (map? (car args))))
        (reply-error msg "enter requires a movement ctx")
        (let ((room (root-start-room)))
          (if room
              (ma-reply! msg (list :entrance room))
              (ma-reply! msg (list :deny "root has no start room configured")))))))

(set-internal-rpc-method! :register
  (lambda (args msg)
    (let ((subscriber (msg-from msg))
          (ctx (runtime-ctx)))
      (cond ((not (null? args))
             (reply-error msg "usage: :register"))
            ((not (root-local-actor? subscriber))
             (reply-error msg "root registration requires a local full actor DID-URL"))
            ((not ctx)
             (reply-error msg "root service ctx is not configured with full DID-URLs"))
            (else
             (begin
               (remember-root-subscriber! subscriber)
               (ma-send! (canonical-actor subscriber) (list :ctx ctx))
               (reply-ok msg)))))))

(define (handle-root-orphan! args msg)
  (let ((actor (arg-at-or-false args 0))
        (parent (arg-at-or-false args 2)))
    (cond ((or (not (= (list-length args) 3))
               (not (equal? (arg-at-or-false args 1) "from")))
           (reply-error msg "usage: :orphan <actor> from <parent>"))
          ((not (root-local-actor? actor))
           (reply-error msg "orphan actor must belong to this runtime"))
          ((not (is-did-url? parent))
           (reply-error msg "orphan parent must be a DID-URL"))
          ((entity-live? actor)
           (begin
             (ma-send! (canonical-actor actor)
                       (list :orphan-root (canonical-actor (msg-from msg))
                             (canonical-actor parent)))
             (reply-ok msg)))
          ((not (same-actor? (msg-from msg) parent))
           (reply-error msg "only the named parent may request unavailable orphan repair"))
          (else
           (begin
             (ma-send! (canonical-actor parent)
                       (list :parent (root-orphan-repair-ctx actor)))
             (reply-ok msg))))))

(set-cmd-method! :orphan handle-root-orphan!)

(set-rpc-method! :orphans?
  (lambda (args msg)
    (if (null? args)
        (reply-ok-with msg (root-orphan-ctxs))
        (reply-error msg "usage: :orphans?"))))

(define (transfer-ctx-valid? ctx)
  (and (map? ctx)
       (non-empty-string? (map-ref ctx "id" ""))
       (is-did-url? (map-ref ctx "requestor" ""))
       (is-did-url? (map-ref ctx "item" ""))
       (is-did-url? (map-ref ctx "container" ""))))

(define (put-ctx-valid? ctx) (transfer-ctx-valid? ctx))
(define (take-ctx-valid? ctx) (transfer-ctx-valid? ctx))

(define (send-transfer-event! event ctx status reason)
  (let ((full-ctx (if reason
                      (map-set (map-set ctx "status" status) "reason" reason)
                      (map-set ctx "status" status))))
    (ma-send! (canonical-actor (map-ref ctx "requestor" ""))
              (list event full-ctx))))

(define (send-put-event! put-ctx status reason)
  (send-transfer-event! :put-event put-ctx status reason))

(define (send-take-event! take-ctx status reason)
  (send-transfer-event! :take-event take-ctx status reason))

; item initiates put: root is a pure relay — spatial ("here") admission is
; enforced peer-to-peer by the container itself via the ctx-passing protocol,
; never by root (see container.ma's node-child-admission-error).
(set-internal-rpc-method! :put-request
  (lambda (args msg)
    (cond ((null? args)
           (reply-error msg "usage: :put-request <put-ctx>"))
          ((not (put-ctx-valid? (car args)))
           (reply-error msg "invalid put-ctx"))
          (else
           (let* ((put-ctx (car args))
                  (item (map-ref put-ctx "item" ""))
                  (container (map-ref put-ctx "container" "")))
             (begin
               (send-put-event! put-ctx "ok" #f)
               ; Container gate: validates locked/full/here and notifies requestor on refusal.
               (ma-send! (canonical-actor container) (list :put put-ctx))
               ; Item executes: drives propose-node-parent! to container.
               (ma-send! (canonical-actor item) (list :put put-ctx))
               (reply-ok-with msg (map-ref put-ctx "id" ""))))))))

; container initiates take: root is a pure relay — spatial ("here") admission
; is enforced peer-to-peer by the container itself, never by root.
(set-internal-rpc-method! :take-request
  (lambda (args msg)
    (cond ((null? args)
           (reply-error msg "usage: :take-request <take-ctx>"))
          ((not (take-ctx-valid? (car args)))
           (reply-error msg "invalid take-ctx"))
          (else
           (let* ((take-ctx (car args))
                  (item (map-ref take-ctx "item" "")))
             (begin
               (send-take-event! take-ctx "ok" #f)
               ; Item decides if requestor may hold it (overridable :take handler).
               (ma-send! (canonical-actor item) (list :take take-ctx))
               (reply-ok-with msg (map-ref take-ctx "id" ""))))))))
