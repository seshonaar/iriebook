# Translation planning budget

Plans for chapter translation, translation assessment and source updates reserve completion
capacity before they pack source text. The budget is a planning policy, not a claim that every
model tokenizes identically.

## Useful output and reasoning

Each batch has a useful answer reservation derived from the declared model window: a quarter of
the declared window, clamped between 1,024 and 32,768 tokens. A connection that declares no
window uses the 128,000-token fallback. The source allowance is computed from this useful answer
reservation; a larger declared window does not keep increasing a batch's source size beyond the
reservation cap.

Reasoning effort is added on top of the useful answer reservation as an allowance, as a
percentage of that reservation: `none` adds 5%, `minimal` adds 15%, `low` adds 50%, `medium` adds
65% and `high` adds 75%. The total completion reservation — useful answer plus reasoning
allowance — is what the provider receives as `max_tokens`. Reasoning therefore consumes extra
completion capacity and context-window room without shrinking the useful answer or the source a
batch can carry. Safety headroom (one sixteenth of the window, clamped between 256 and 8,192) and
fixed protocol overhead (512) are reserved separately.

The context window must hold the packed input, the total completion reservation, safety headroom
and protocol overhead. When a window is too small for those reservations, planning is refused
rather than shrinking the answer reservation or truncating input.

## Source sizing and refusals

Source size is estimated as UTF-8 bytes divided by three, rounded up. Translation reserves useful
answer capacity at 160% of the source estimate; assessment reserves it at 50% of the paired
source and translation input.

Paragraphs are never split by the planner: a passage ends only at a blank line. When one
paragraph needs more estimated tokens than a batch has available for source text, the plan is
refused with the required and available amounts. The limit comes from the useful answer
reservation and output ratio, so choosing a model with a larger context window does not raise it;
split the oversized paragraph in the source or choose a plan that reserves more useful output.

## Durable plans

Every durable operation records its budget: the context window, total output reservation,
reasoning allowance, safety headroom, protocol overhead and reasoning effort. Resuming a plan
uses the recorded budget and effort rather than the connection's current settings. Records
written before the reasoning allowance was recorded load with a zero allowance; their recorded
output reservation and planned batches are reused unchanged.
