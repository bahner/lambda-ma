; Free movable thing actor.
; Authority lives in thing state: owner + parent.

(define THING_PROTOCOL "/ma/thing/0.0.1")

; Persistent state accessors. owner/set-owner!/recovery-secret/set-recovery-secret!/
; recovery-secret/set-recovery-secret!/owner-caller? live in node.ma.
(define (name)
  (let ((n (get-prop "name")))
    (if n n "thing")))

(define (description)
  (let ((d (get-prop "description")))
    (if d d "A small movable thing.")))

(define (nick)
  (let ((n (get-prop "nick")))
    (if n n (name))))

(define (node-protocol) THING_PROTOCOL)
(define (node-kind) "thing")
(define (node-name) (name))
(define (node-nick) (nick))
(define (node-description) (description))


; Public methods.
(set-rpc-method! :about
  (lambda (args msg)
    (reply-ok-with msg
      (string-append
        (name) "\n"
        (description) "\n"
        "owner: " (if (owner) (owner) "(none)") "\n"
        "parent: " (if (equal? (node-parent) "") "(none)" (node-parent))))))

(set-rpc-method! :look
  (lambda (args msg)
    (reply-ok-with msg (string-append (name) "\n" (description)))))

(set-rpc-method! :where? handle-node-where?)

(set-internal-rpc-method! :report-parent handle-node-report-parent!)

(set-rpc-method! :owner handle-node-owner)
(set-rpc-method! :owner? handle-node-owner?)

(set-rpc-method! :set-recovery-secret handle-node-set-recovery-secret!)

(set-cmd-method! :claim handle-node-claim!)

; Avatar-initiated item moves (:put) and root-relayed item takes (:take) share
; one node.ma body each — identical for thing/agent/trigger.
(set-rpc-method! :put handle-node-put!)
(set-cmd-method! :take handle-node-take-relay!)

; Parent-mediated transfer: the object proposes itself to a new parent
; (ma-spec sec 6); direct did calls are deliberately rejected. Shared body
; lives in node.ma as handle-node-set-parent!.
(set-cmd-method! :set-parent handle-node-set-parent!)

; :hold implicitly targets the caller (msg-from) as new parent - no argument.
; Shared body lives in node.ma as handle-node-hold!.
(set-cmd-method! :hold handle-node-hold!)

(set-cmd-method! :recycle handle-node-recycle!)

(define (on-signal term)
  (cond ((equal? (verb-of term) :start)
      (node-start-handshake!))
        ((equal? (verb-of term) :shutdown)
         (begin
           (node-announce-departure!)
           (ma-save-state!)))
        (else #f)))
