export const meta = {
  name: 'research-and-verify',
  summary: 'Research a topic, verify it, recommend',
  phases: [
    { title: 'Research', detail: 'two angles in parallel' },
    { title: 'Verify', detail: 'check the claims' },
    { title: 'Recommend' },
  ],
}

const schema = { title: 'not a phase', type: 'object' }
await agent('Find the facts.', { label: 'research:github', phase: 'Research' })
