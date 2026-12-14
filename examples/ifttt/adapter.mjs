import { run } from "../run.mjs";

const resources = {
  getRecommendations: "Recommendation",
  listConnections: "Connection",
  listApplets: "Applet",
  listActivity: "ActivityItem",
};
const adapter = {
  async reset(fixture) {
    this.records = fixture.records;
    this.guests = fixture.unauthenticated;
    this.firstAppletId = fixture.settings?.firstAppletId;
  },
  async perform({ actor, action, inputs }) {
    if (this.guests.includes(actor)) return { error: "sign_in_required" };
    const owned = this.records.filter((record) => record.owner === actor);
    if (Object.hasOwn(resources, action))
      return {
        value: owned.filter((record) => record.type === resources[action]).map((record) => record.value),
      };
    if (action === "createApplet") {
      const d = inputs.draft;
      if (!d.title || !d.trigger || !d.action) return { error: "incomplete_draft" };
      const value = { ...d, id: this.firstAppletId ?? "new-" + this.records.length, state: "active" };
      this.firstAppletId = undefined;
      this.records.push({ owner: actor, type: "Applet", value });
      return { value };
    }
    if (action === "listActiveApplets")
      return {
        value: owned
          .filter((r) => r.type === "Applet" && r.value.state === "active")
          .map((r) => r.value),
      };
    if (action === "pollingInterval") return { value: { Free: 60, Pro: 5 }[inputs.plan] };
    if (action === "evaluateFilter")
      return { value: inputs.conditionMatches && inputs.skipOnMatch ? "skip-action" : "run-action" };
    if (action === "authorizeService") {
      const value = { id: "connection-" + inputs.service, service: inputs.service, label: inputs.label };
      this.records.push({ owner: actor, type: "Connection", value });
      return { value };
    }
    if (action === "removeConnection") {
      this.records = this.records.filter(
        (r) => !(r.owner === actor && r.type === "Connection" && r.value.service === inputs.service),
      );
      const dependent = owned
        .filter(
          (r) =>
            r.type === "Applet" &&
            [r.value.trigger.service, r.value.action.service].includes(inputs.service),
        )
        .map((r) => r.value);
      for (const applet of dependent) applet.state = "archived";
      return { value: dependent };
    }
    const match = owned.find(
      (record) => record.type === "Applet" && record.value.id === inputs.appletId,
    );
    if (!match) return { error: "unavailable" };
    if (action === "setAppletEnabled" || action === "restoreApplet") {
      const services = owned.filter((r) => r.type === "Connection").map((r) => r.value.service);
      const prerequisites = [match.value.trigger.service, match.value.action.service];
      if (match.value.state === "archived" && !prerequisites.every((key) => services.includes(key))) {
        return { error: "service_required" };
      }
    }
    if (action === "setAppletEnabled") {
      if (match.value.state === "archived") {
        return { error: "unavailable" };
      }
      match.value.state = inputs.enabled ? "active" : "disabled";
    }
    if (action === "restoreApplet") {
      if (match.value.state !== "archived") return { error: "unavailable" };
      match.value.state = "active";
    }
    if (action === "archiveApplet") match.value.state = "archived";
    if (action === "listRuns")
      return {
        value: owned
          .filter((record) => record.type === "Run" && record.value.appletId === inputs.appletId)
          .map((record) => record.value),
      };
    if (!["archiveApplet", "getApplet", "setAppletEnabled", "restoreApplet"].includes(action))
      throw new Error("Unknown Applet action " + action);
    return { value: match.value };
  },
};

await run(adapter);
