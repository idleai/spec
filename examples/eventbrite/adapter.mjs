import assert from "node:assert/strict";
import { runActions } from "../run.mjs";

await runActions({
  publishEvent(s, { event, visibility }) {
    return s.edit("Event", event, { visibility, published: true });
  },
  remainingForDate(s, { admission }) {
    return s.get("Admission", admission);
  },
  issueOrder(s, { admission, order, price }) {
    const a = s.get("Admission", admission);
    assert.ok(s.get("Event", a.event).published);
    if (!a.available) return s.error("sold_out");
    a.available--;
    const ticket = "ticket-" + order;
    s.put("Ticket", { id: ticket, order, used: false });
    return s.put("Order", {
      id: order,
      event: a.event,
      ticket,
      price,
      quantity: 1,
      status: "issued",
      started: false,
    });
  },
  retrieveTicket(s, { order }) {
    return s.get("Ticket", s.get("Order", order).ticket);
  },
  cancelFreeOrder(s, { order }) {
    const o = s.get("Order", order);
    if (o.price > 0) return s.error("paid_order");
    assert.ok(!o.started);
    o.status = "canceled";
    return o;
  },
  singleTicketOptions(s, { order }) {
    const o = s.get("Order", order);
    assert.ok(o.quantity > 1);
    return { order, contact: "organizer", quantity: o.quantity };
  },
  requestRefund(s, { order }) {
    assert.ok(s.get("Order", order).price > 0);
    return s.put("Refund", { order, state: "requested" }, order);
  },
  decideRefund(s, { order }, actor) {
    assert.equal(actor, "organizer");
    return s.edit("Refund", order, { state: "approved" });
  },
  scanTicket(s, { ticket }) {
    const t = s.get("Ticket", ticket);
    if (t.used) return s.error("already_used");
    t.used = true;
    return t;
  },
  payoutStatus(s, { businessDaysSinceEnd, bankConfirmed }) {
    const sent = businessDaysSinceEnd >= 3;
    return { daysAfterEnd: businessDaysSinceEnd, sent, deposited: sent && bankConfirmed };
  },
});
