import { runActions } from "../run.mjs";

await runActions({
  findRooms(s, { destination, nights }) {
    return s
      .values("Room")
      .filter(
        (r) => r.destination === destination && nights.every((n) => r.availableNights.includes(n)),
      );
  },
  roomAmounts(s, { room }) {
    const r = s.get("Room", room);
    return { display: r.display, additional: r.additional, payable: r.display + r.additional };
  },
  previewOrder(s, { room }) {
    const r = s.get("Room", room),
      token = "preview-" + room;
    return s.put("Preview", { token, room, total: r.display + r.additional, cutoff: r.cutoff }, token);
  },
  confirmRoom(s, { token, guest }) {
    const p = s.get("Preview", token, false);
    if (!p) return s.error("unknown_token");
    return s.put("Order", { id: "order-" + token, room: p.room, guest, state: "confirmed" });
  },
  guestOrders(s, { guest }) {
    return s.values("Order").filter((o) => o.guest === guest);
  },
  roomPenalty(s, { room, at }) {
    const r = s.get("Room", room);
    return at < r.cutoff ? 0 : r.penalty;
  },
  flightConditions(s, { fare }) {
    return s.get("FlightFare", fare);
  },
  completeQualifyingStay(s, { member, booking }) {
    const m = s.get("Membership", member);
    if (s.first("qualifying-completion", member, booking)) m.completedWithinWindow++;
    if (m.completedWithinWindow >= 5) m.level = Math.max(m.level, 2);
    return m;
  },
  acknowledgeChange(s, { message }) {
    return s.edit("Message", message, { acknowledged: true });
  },
});
