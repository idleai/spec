import { runActions } from "../run.mjs";

await runActions({
  publishJob(s, a) {
    return s.edit("Job", a.job, { state: "published" });
  },
  submitProposal(s, a) {
    const p = s.get("Proposal", a.proposal);
    if (s.get("Job", p.job).state !== "published") return s.error("job_closed");
    return Object.assign(p, {
      state: "submitted",
      bid: a.bid,
      letter: a.letter,
      boost: a.boost,
      connectsSpent: a.required + a.boost,
    });
  },
  priceBoost(s, { required, optional }) {
    return { required, optional, total: required + optional };
  },
  withdrawProposal(s, { proposal }) {
    return s.edit("Proposal", proposal, { state: "withdrawn" });
  },
  reapply(s, { previous, replacement, required }) {
    const p = s.get("Proposal", previous);
    if (p.state !== "withdrawn" || p.boost || s.get("Job", p.job).state !== "published")
      return s.error("ineligible");
    return s.put("Proposal", { ...p, id: replacement, state: "submitted", connectsSpent: required });
  },
  shortlistProposal(s, { proposal }) {
    return s.edit("Proposal", proposal, { state: "shortlisted" });
  },
  acceptOffer(s, { offer }, actor) {
    const o = s.get("Offer", offer);
    if (o.freelancer !== actor) return s.error("wrong_freelancer");
    s.put("Contract", { id: "contract-" + offer, offer, freelancer: actor });
    return Object.assign(o, { status: "accepted" });
  },
  readContract(s, { offer }) {
    return s.values("Contract").find((c) => c.offer === offer);
  },
  settleMilestone(s, { milestone, elapsedDays }) {
    const m = s.get("Milestone", milestone);
    if (m.state === "review" && m.funded > 0 && elapsedDays >= m.reviewDays) m.state = "released";
    return m;
  },
  recordTime(s, { entry, minutes, source }) {
    return s.put("TimeEntry", {
      id: entry,
      minutes,
      source,
      protectionEligible: source === "eligible-tracked",
    });
  },
});
