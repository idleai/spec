import assert from "node:assert/strict";
import { runActions } from "../run.mjs";

await runActions({
  addCourse(s, { course }) {
    return s.get("Course", course, false) ?? s.put("Course", { id: course, current: 1, completed: [] });
  },
  placeLearner(s, { course, firstUnit }) {
    return s.edit("Course", course, {
      current: firstUnit,
      completed: Array.from({ length: firstUnit - 1 }, (_, i) => i + 1),
    });
  },
  openSection(s, { course, unit }) {
    const c = s.get("Course", course);
    return c.current === unit || c.completed.includes(unit) ? c : s.error("locked");
  },
  finishLesson(s, { learner, lesson, xpAward }) {
    const p = s.get("Progress", learner);
    if (s.first("xp", learner, lesson)) p.xp += xpAward;
    return p;
  },
  startPractice(s, { skill, offered }) {
    return { skill, available: offered };
  },
  advancePracticeDay(s, { learner, day, practiced }) {
    const p = s.get("Progress", learner);
    if (day <= p.currentDay) return p;
    p.currentDay = day;
    p.frozenDay = false;
    if (practiced) p.streak++;
    else if (p.freezes > 0) {
      p.freezes--;
      p.frozenDay = true;
    } else p.streak = 0;
    return p;
  },
  exerciseCost(s, { mode, phase, regularUnits }) {
    assert.equal(mode, "energy", "This worked meter contract applies to Energy releases");
    return { mode, phase, units: phase === "correction" ? 0 : regularUnits };
  },
  acceptFamilyInvite(s, { plan, learner }) {
    const p = s.get("Subscription", plan);
    if (!p.members.includes(learner)) {
      if (p.members.length >= p.seats) return s.error("plan_full");
      p.members.push(learner);
    }
    return p;
  },
});
