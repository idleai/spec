import assert from "node:assert/strict";
import { runActions } from "../run.mjs";

await runActions({
  findOpenSlots(s, hours) {
    const first = Math.max(...Object.values(hours));
    return s
      .values("Slot")
      .filter((v) => v.hour >= first && !v.occupied)
      .sort((a, b) => a.hour - b.hour);
  },
  bookSlot(s, { appointment, slot }) {
    const t = s.get("Slot", slot);
    if (t.occupied) return s.error("slot_taken");
    t.occupied = true;
    return s.put("Appointment", {
      id: appointment,
      slot,
      status: "confirmed",
      notes: [],
      forms: [],
      deposit: 0,
      method: "at-venue",
    });
  },
  bookingRequirements(s, { requiresCard, deposit }) {
    return { cardRequired: requiresCard, prepay: deposit };
  },
  moveBooking(s, { appointment, slot }) {
    const a = s.get("Appointment", appointment),
      next = s.get("Slot", slot);
    if (slot === a.slot) return a;
    if (next.occupied) return s.error("slot_taken");
    s.get("Slot", a.slot).occupied = false;
    next.occupied = true;
    a.slot = slot;
    return a;
  },
  cancelBooking(s, { appointment }) {
    const a = s.get("Appointment", appointment);
    if (a.status === "confirmed") {
      s.get("Slot", a.slot).occupied = false;
      a.status = "canceled";
    }
    return a;
  },
  readBooking(s, { appointment }) {
    return s.get("Appointment", appointment);
  },
  cancellationCharge(s, { requested, agreed }) {
    return Math.min(requested, agreed);
  },
  refundDeposit(s, { appointment }) {
    const a = s.get("Appointment", appointment),
      amount = a.deposit;
    a.deposit = 0;
    return { appointment, amount, method: a.method, status: a.status };
  },
  roleAccess(s, { role }) {
    const p = s.get("RolePolicy", role);
    return { role, catalog: p.catalog, payments: p.payments };
  },
  setRoleAccess(s, { role, catalog, payments }, actor) {
    assert.equal(actor, "administrator");
    s.edit("RolePolicy", role, { catalog, payments });
    return { role, catalog, payments };
  },
});
