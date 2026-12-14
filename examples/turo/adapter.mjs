import assert from "node:assert/strict";
import { runActions } from "../run.mjs";

await runActions({
  findPickupCars(s, { location, exact }) {
    return s.values("Vehicle").filter((v) => v.pickup === location || (!exact && v.near === location));
  },
  tripCharges(s, { rental, protection, fee }) {
    return { rental, protection, fee, total: rental + protection + fee };
  },
  cancelRefundableTrip(s, { trip, atMinute }) {
    const t = s.get("Trip", trip),
      elapsed = atMinute - 60 * t.bookedHour,
      lead = t.startHour - t.bookedHour;
    if (elapsed < 0 || elapsed > 60 || lead < 0 || lead >= 24) return s.error("outside_example_window");
    t.state = "canceled";
    return { trip, state: t.state, refund: t.paid };
  },
  submitDriverPhotos(s, { trip, license, selfie }) {
    return s.edit("Trip", trip, { driverLicense: license, driverSelfie: selfie });
  },
  verifyDriver(s, { trip }, actor) {
    assert.equal(actor, "host");
    const t = s.get("Trip", trip);
    if (!t.driverLicense || !t.driverSelfie) return s.error("missing_photos");
    t.verified = true;
    return t;
  },
  extendTrip(s, { trip, untilHour, autoEligible }) {
    const t = s.get("Trip", trip);
    if (autoEligible) t.endHour = untilHour;
    return s.put(
      "Extension",
      { trip, requestedEnd: untilHour, outcome: autoEligible ? "applied" : "pending" },
      trip,
    );
  },
  eligibility(s, { hasAccount, age, eligibleCar, insured }) {
    const ageOk = age >= 21;
    return {
      account: hasAccount,
      ageOk,
      carOk: eligibleCar,
      insured,
      eligible: hasAccount && ageOk && eligibleCar && insured,
    };
  },
  fileDamageReport(s, { trip, reportHour }) {
    const elapsedHours = reportHour - s.get("Trip", trip).endHour;
    return s.put(
      "DamageReport",
      { trip, elapsedHours, withinWindow: elapsedHours >= 0 && elapsedHours <= 24 },
      trip,
    );
  },
  requestReturnPlace(s, { trip, place, supported }) {
    s.get("Trip", trip);
    return supported
      ? s.put("ReturnChange", { trip, requested: place, outcome: "pending" }, trip)
      : s.error("unsupported");
  },
});
