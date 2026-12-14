// An in-memory implementation of the three operations in model.yaml.
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";

const bookings = new Map();
const adapter = {
  reset(fixture) {
    bookings.clear();
    for (const { value } of fixture.records) bookings.set(value.id, value);
  },

  perform({ actor, action, inputs }) {
    if (action === "reserveDesk") {
      const { desk, day } = inputs;
      for (const row of bookings.values()) {
        if (row.desk === desk && row.day === day && row.status === "confirmed") {
          return { error: "occupied" };
        }
      }
      const id = "booking-" + (bookings.size + 1);
      const value = { id, desk, day, owner: actor, status: "confirmed" };
      bookings.set(id, value);
      return { value };
    }

    const value = bookings.get(inputs.id);
    if (!value || value.owner !== actor) return { error: "unavailable" };
    if (action === "cancelBooking") value.status = "canceled";
    else if (action !== "readBooking") throw new Error("Unknown action " + action);
    return { value };
  },
};

const harness = resolve(process.argv[2], "acceptance/run-case.mjs");
const { caseIds, runCase } = await import(pathToFileURL(harness));
for (const id of caseIds) {
  await runCase(id, adapter);
  console.log("PASS", id);
}
