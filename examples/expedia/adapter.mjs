import { runActions } from "../run.mjs";

await runActions({
  saveStay(s, { trip, property }) {
    const t = s.get("Trip", trip);
    if (!t.saved.includes(property)) t.saved.push(property);
    return t;
  },
  readTrip(s, { trip }) {
    return s.get("Trip", trip);
  },
  queueConfirmation(s, { reservation }) {
    const r = s.get("Reservation", reservation);
    return s.put(
      "Notice",
      {
        reservation,
        service: r.service,
        price: r.price,
        currency: r.currency,
        destination: r.contact,
        state: "queued",
      },
      reservation,
    );
  },
  collectionTerms(s, { timing, currency }) {
    return { timing, collector: timing === "later" ? "property" : "Expedia", currency };
  },
  priceCancellation(s, { supplierFee, administration }) {
    return { supplier: supplierFee, administration, total: supplierFee + administration };
  },
  readFare(s, { fare }) {
    return s.get("Fare", fare);
  },
  postEarnings(s, { reservation, traveled, postingWindowElapsed }) {
    const r = s.get("Reward", reservation);
    if (traveled && postingWindowElapsed) {
      r.available += r.pending;
      r.pending = 0;
    }
    return r;
  },
  checkRate(s, { rate, quoted }) {
    const r = s.get("RoomRate", rate);
    return { rate, quoted, current: r.price, currency: r.currency, changed: r.price !== quoted };
  },
  updateRate(s, { rate, price, inventory }) {
    return s.edit("RoomRate", rate, { price, available: inventory });
  },
});
