import assert from "node:assert/strict";
import { runActions } from "../run.mjs";

await runActions({
  previewTransfer(s, { recipient, amount, source, target }) {
    return { recipient, amount, source, target };
  },
  chooseRate(s, { deadlineMinute, receivedMinute, guaranteed, live, withinLimit }) {
    if (receivedMinute <= deadlineMinute) return { rateMillionths: guaranteed, outcome: "guaranteed" };
    if (withinLimit) return { rateMillionths: live, outcome: "live" };
    return { rateMillionths: 0, outcome: "review" };
  },
  cancelSchedule(s, { transfer, minute }) {
    const t = s.get("Transfer", transfer);
    if (minute > t.cutoffMinute) return s.error("cutoff_passed");
    t.state = "canceled";
    return t;
  },
  returnRoute(s, { transfer }) {
    assert.equal(s.get("Transfer", transfer).state, "completed");
    return { transfer, action: "ask-receiving-bank-to-reject" };
  },
  cancelUnpaid(s, { transfer }) {
    const t = s.get("Transfer", transfer);
    if (t.state === "completed") return s.error("already_completed");
    assert.equal(t.state, "unpaid");
    t.state = "canceled";
    return t;
  },
  readTransfer(s, { transfer }) {
    return s.get("Transfer", transfer);
  },
  checkAddressProof(s, { profileName, profileAddress, documentName, documentAddress, clear }) {
    const equal = (a, b) => a.trim().toLowerCase() === b.trim().toLowerCase();
    const nameMatches = equal(profileName, documentName),
      addressMatches = equal(profileAddress, documentAddress);
    return { nameMatches, addressMatches, eligible: clear && nameMatches && addressMatches };
  },
  domesticUsdDetails(s, { account }) {
    return s.get("AccountDetails", account);
  },
  dispatchScheduled(s, { transfer, available }) {
    const t = s.get("Transfer", transfer);
    assert.equal(t.state, "scheduled");
    t.state = available < t.amount ? "failed" : "dispatched";
    return t;
  },
});
