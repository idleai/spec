import assert from "node:assert/strict";
import { run } from "../run.mjs";

// Fixture dates use a fixed offset and amounts are in US cents.
const day = 86400000;
const overlaps = (s, t) => s.checkIn < t.checkOut && t.checkIn < s.checkOut;
function nextDay(at) {
  const local = Date.parse(at.slice(0, 19) + "Z") + day;
  return new Date(local).toISOString().slice(0, 19) + at.slice(19);
}
function localTime(date, time) {
  return Date.parse(date + "T" + time + ":00-07:00");
}
const value = (value) => ({ value });
const error = (error) => ({ error });

class Homes {
  reset(fixture) {
    this.data = fixture.records;
    this.settings = fixture.settings;
  }
  rows(type) {
    return this.data.filter((r) => r.type === type).map((r) => r.value);
  }
  find(type, id) {
    return this.rows(type).find((r) => r.id === id);
  }
  put(owner, type, item) {
    this.data.push({ owner, type, value: item });
    return item;
  }
  home(id) {
    return this.find("Home", id);
  }
  price(s) {
    const h = this.home(s.homeId),
      nights = (Date.parse(s.checkOut) - Date.parse(s.checkIn)) / day;
    const nightsCents = nights * h.nightCents,
      taxCents = h.taxByNights[nights],
      cleaningCents = h.cleaningCents;
    return {
      ...s,
      currency: h.currency,
      nights,
      nightsCents,
      cleaningCents,
      taxCents,
      totalCents: nightsCents + cleaningCents + taxCents,
    };
  }
  free(h, s) {
    if (
      this.rows("Night").some(
        (n) => n.homeId === h.id && n.date >= s.checkIn && n.date < s.checkOut && n.state !== "open",
      )
    )
      return false;
    if (
      this.rows("Request").some(
        (r) => r.state === "awaiting-payment" && r.selection.homeId === h.id && overlaps(s, r.selection),
      )
    )
      return false;
    return !this.rows("Reservation").some(
      (r) => r.homeId === h.id && r.state !== "canceled" && overlaps(s, r),
    );
  }
  bookingView(b) {
    if (b.selection) {
      const q = this.price(b.selection);
      const view = {
        id: b.id,
        state: b.state,
        ...b.selection,
        currency: q.currency,
        totalCents: q.totalCents,
        held: b.state === "awaiting-payment",
        hostDeadline: b.hostDeadline,
      };
      if (b.paymentDeadline) view.paymentDeadline = b.paymentDeadline;
      if (b.reservationId) view.reservationId = b.reservationId;
      return view;
    }
    const changes = this.rows("Change").filter((c) => c.quote.reservationId === b.id);
    const view = {
      id: b.id,
      state: b.state,
      homeId: b.homeId,
      checkIn: b.checkIn,
      checkOut: b.checkOut,
      guests: b.guests,
      totalCents: b.totalCents,
      currency: b.currency,
      changeCount: changes.length,
    };
    if (changes.length) view.changeState = changes.at(-1).state;
    return view;
  }
  confirm(who, stay) {
    const id = this.settings.identifiers.firstReservation,
      q = this.price(stay);
    return this.put(who, "Reservation", {
      id,
      guest: who,
      invited: this.settings.acceptedInvitations[id] || [],
      state: "confirmed",
      ...stay,
      currency: q.currency,
      totalCents: q.totalCents,
      paidCents: q.totalCents,
    });
  }
  reprice(reservation, proposed) {
    const q = this.price(proposed);
    return {
      reservationId: reservation.id,
      selection: proposed,
      currency: q.currency,
      oldTotalCents: reservation.totalCents,
      newTotalCents: q.totalCents,
      deltaCents: q.totalCents - reservation.totalCents,
    };
  }
  recordPayment(reservation, causeId, delta) {
    const present = this.rows("Adjustment").find(
      (a) => a.causeId === causeId && a.reservationId === reservation.id,
    );
    if (present) return present;
    return this.put(reservation.guest, "Adjustment", {
      id: "AD-" + causeId,
      reservationId: reservation.id,
      causeId,
      currency: reservation.currency,
      deltaCents: delta,
      destination: delta < 0 ? "original-payment-method" : "original-card",
    });
  }
  conversation(context, actor) {
    const homeId =
      context.kind === "listing"
        ? context.id
        : context.kind === "request"
          ? this.find("Request", context.id).selection.homeId
          : this.find("Reservation", context.id).homeId;
    const guest =
      context.kind === "listing"
        ? undefined
        : context.kind === "request"
          ? this.find("Request", context.id).guest
          : this.find("Reservation", context.id).guest;
    const host = this.home(homeId).host;
    const found = this.rows("Thread").find(
      (t) => JSON.stringify(t.context) === JSON.stringify(context) && [t.guest, t.host].includes(actor),
    );
    if (found) return found;
    assert.ok(guest === undefined || [guest, host].includes(actor));
    assert.ok(guest || actor !== host);
    return this.put(guest || actor, "Thread", {
      id: "TH" + (this.rows("Thread").length + 1),
      homeId,
      context,
      guest: guest || actor,
      host,
      messages: [],
    });
  }
  perform({ actor, action, inputs: x }) {
    const s = x.stay,
      b = this.find("Request", x.requestId),
      r = this.find("Reservation", x.reservationId),
      c = this.find("Change", x.changeId);
    switch (action) {
      case "refundExpiredRequest": {
        assert.equal(actor, "system");
        assert.equal(b.state, "expired");
        const charged = this.rows("RequestCharge").find((row) => row.request === b.id);
        assert.ok(charged);
        charged.state = "refunded";
        return value(charged);
      }
      case "respondToMoneyRequest": {
        const req = this.find("MoneyRequest", x.requestId);
        assert.equal(actor, req.recipient);
        assert.equal(req.response, "open");
        req.response = x.response;
        req.offeredCents =
          x.response === "pay" ? req.requestedCents : x.response === "counter" ? x.counterCents : 0;
        return value(req);
      }
      case "searchHomes":
        return value(
          this.rows("Home")
            .filter(
              (h) =>
                h.city === x.criteria.city &&
                h.capacity >= x.criteria.guests &&
                x.criteria.amenities.every((a) => h.amenities.includes(a)) &&
                this.free(h, x.criteria),
            )
            .map((h) => h.id),
        );
      case "blockNight":
        assert.equal(actor, this.home(x.homeId).host);
        return value(
          this.put(actor, "Night", { homeId: x.homeId, date: x.date, state: "manually-blocked" }),
        );
      case "quoteStay":
        return value(this.price(s));
      case "openThread":
        return value(this.conversation(x.context, actor));
      case "sendMessage": {
        const t = this.conversation(x.context, actor);
        t.messages.push({ author: actor, body: x.body });
        return value(t);
      }
      case "bookInstantly":
        assert.equal(this.home(s.homeId).bookingMode, "instant");
        assert.ok(this.free(this.home(s.homeId), s));
        return value(this.bookingView(this.confirm(actor, s)));
      case "requestStay": {
        assert.ok(this.free(this.home(s.homeId), s));
        const ids = this.settings.identifiers,
          id = this.rows("Request").length ? ids.nextRequest : ids.firstRequest;
        const newRequest = this.put(actor, "Request", {
          id,
          guest: actor,
          state: "pending",
          selection: s,
          submittedAt: x.at,
          hostDeadline: nextDay(x.at),
        });
        return value(this.bookingView(newRequest));
      }
      case "decideBooking":
        assert.equal(actor, this.home(b.selection.homeId).host);
        assert.equal(b.state, "pending");
        assert.ok(Date.parse(x.at) < Date.parse(b.hostDeadline));
        if (x.decision === "decline") b.state = "declined";
        else if (this.settings.firstCardAttempt === "declined") {
          b.state = "awaiting-payment";
          b.paymentDeadline = nextDay(x.at);
        } else {
          b.state = "accepted";
          b.reservationId = this.confirm(b.guest, b.selection).id;
        }
        return value(this.bookingView(b));
      case "withdrawRequest":
        assert.equal(actor, b.guest);
        assert.equal(b.state, "pending");
        b.state = "withdrawn";
        return value(this.bookingView(b));
      case "expireRequest":
        assert.equal(actor, "system");
        assert.equal(b.state, "pending");
        assert.ok(Date.parse(x.at) >= Date.parse(b.hostDeadline));
        b.state = "expired";
        return value(this.bookingView(b));
      case "expirePayment":
        assert.equal(actor, "system");
        assert.equal(b.state, "awaiting-payment");
        assert.ok(Date.parse(x.at) >= Date.parse(b.paymentDeadline));
        b.state = "withdrawn";
        return value(this.bookingView(b));
      case "retryPayment":
        assert.equal(actor, b.guest);
        assert.equal(b.state, "awaiting-payment");
        assert.ok(Date.parse(x.at) < Date.parse(b.paymentDeadline));
        assert.equal(this.settings.replacementCardAttempt, "approved");
        b.state = "accepted";
        b.reservationId = this.confirm(actor, b.selection).id;
        return value(this.bookingView(b));
      case "readBooking": {
        const obj = this.find("Reservation", x.id) || this.find("Request", x.id);
        if (!obj) return error("booking_unavailable");
        const home = this.home(obj.homeId || obj.selection.homeId);
        assert.ok([obj.guest, home.host, ...(obj.invited || [])].includes(actor));
        return value(this.bookingView(obj));
      }
      case "quoteChange":
        return value(this.reprice(r, x.proposed));
      case "proposeChange":
        if (actor !== r.guest) return error("booking_guest_required");
        assert.equal(r.state, "confirmed");
        return value(
          this.put(actor, "Change", {
            id: this.settings.identifiers.firstChange,
            state: "pending",
            quote: this.reprice(r, x.proposed),
          }),
        );
      case "decideChange": {
        const reservation = this.find("Reservation", c.quote.reservationId);
        assert.equal(actor, this.home(reservation.homeId).host);
        assert.equal(c.state, "pending");
        c.state = x.decision === "accept" ? "accepted" : "declined";
        if (c.state === "accepted")
          Object.assign(reservation, c.quote.selection, { totalCents: c.quote.newTotalCents });
        return value(c);
      }
      case "reconcileChange":
        assert.equal(actor, "system");
        assert.equal(c.state, "accepted");
        return value(
          this.recordPayment(this.find("Reservation", c.quote.reservationId), c.id, c.quote.deltaCents),
        );
      case "readBalance": {
        assert.equal(r.guest, actor);
        const adjustments = this.rows("Adjustment").filter((a) => a.reservationId === r.id);
        return value({
          reservationId: r.id,
          currency: r.currency,
          paidCents: r.paidCents,
          adjustments,
          netCents: r.paidCents + adjustments.reduce((a, i) => a + i.deltaCents, 0),
        });
      }
      case "previewCancellation":
        assert.equal(r.guest, actor);
        return value({
          reservationId: r.id,
          currency: r.currency,
          paidCents: r.paidCents,
          refundCents: this.settings.policyRefundCents,
        });
      case "cancelStay":
        assert.equal(r.guest, actor);
        r.state = "canceled";
        this.recordPayment(r, r.id, -this.settings.policyRefundCents);
        return value(this.bookingView(r));
      case "getArrival": {
        const h = this.home(r.homeId);
        assert.ok([r.guest, ...r.invited].includes(actor));
        assert.equal(r.state, "confirmed");
        if (Date.parse(x.at) < localTime(r.checkIn, h.arrivalTime) - 2 * day)
          return error("arrival_not_released");
        return value({
          reservationId: r.id,
          homeId: h.id,
          checkIn: r.checkIn,
          localTime: h.arrivalTime,
          timeZone: h.timeZone,
          instructions: h.entry,
        });
      }
      case "getCheckout": {
        const h = this.home(r.homeId);
        return value({
          reservationId: r.id,
          homeId: h.id,
          checkOut: r.checkOut,
          localTime: h.checkoutTime,
          timeZone: h.timeZone,
          instructions: h.departure,
        });
      }
      case "submitReview": {
        const h = this.home(r.homeId),
          checkOut = localTime(r.checkOut, h.checkoutTime);
        if (
          r.state === "canceled" ||
          Date.parse(x.at) < checkOut ||
          Date.parse(x.at) >= checkOut + 14 * day
        )
          return error("ineligible_review");
        assert.ok([h.host, r.guest].includes(actor));
        r.state = "completed";
        return value(
          this.put(actor, "Review", {
            reservationId: r.id,
            author: actor,
            body: x.body,
            state: "unpublished",
          }),
        );
      }
      case "publishReviews": {
        assert.equal(actor, "system");
        const h = this.home(r.homeId),
          reviews = this.rows("Review").filter((v) => v.reservationId === r.id);
        if (
          new Set(reviews.map((v) => v.author)).size === 2 ||
          Date.parse(x.at) >= localTime(r.checkOut, h.checkoutTime) + 14 * day
        )
          for (const review of reviews) review.state = "published";
        return value(reviews.filter((v) => v.state === "published"));
      }
      default:
        throw new Error("Unknown product action " + action);
    }
  }
}

await run(new Homes());
