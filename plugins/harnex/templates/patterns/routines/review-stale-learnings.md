---
# <!-- harnex-fill: schedule the first tick — when: YYYY-MM-DD -->
cadence: quarterly
owner: harness
prompt: |
  Ask the operator to run /harness-curate; only a person can start it. Then look
  for what no sweep finds: a rule line written against a shortcoming of a model
  or a tool. Check each against the current model and tool, and bring the
  operator the ones that no longer hold. Put the result in the body of the
  commit that sets the next when:.
---
