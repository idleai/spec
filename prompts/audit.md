# Audit one product

Start with the intended outcome. Read the entry without its platform files and summarize what each feature lets a person accomplish. Flag goals that name a menu, repeat a screen title or omit the beneficiary. Then resolve the package and trace the most important success and failure paths.

For each check, follow the shared flow, actor, condition, action, affected record and expected observation. Identify what can change, what must remain true and which role can observe the result. Check reuse, role handoffs, timing boundaries, duplicate attempts and authorization. Distinguish a platform-specific path from a business rule shared by all platforms.

Report evidence and tests separately.

| Question | Evidence to cite |
|---|---|
| Where is the behavior specified? | Feature, flow, step and check IDs. |
| What can a person observe? | Platform, trace and visit. Identify changes in object, account or release. |
| What does the test actually establish? | Case, fixture, action and exact asserted return value or subsequent read. |
| What could still be wrong? | A plausible incorrect implementation that passes, or a deliberately broken implementation that failed. |

Grade each outcome as directly asserted, partially asserted or untested. Independently grade each platform as full, partial or absent evidence. Use explicit denominators. A shared step linked to a single visit does not establish a whole journey. A passing adapter is evidence about that adapter. A declared transition does not prove that storage implements it.

Return the highest-impact defects first with file paths and stable IDs. For each gap, propose the smallest discriminating test. Rebuild from the portable document and compare the generated outputs. Report skipped tests, unavailable services and unverified assumptions.
