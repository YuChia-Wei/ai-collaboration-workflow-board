const createdAt = new Intl.DateTimeFormat("zh-TW", {
  year: "numeric", month: "2-digit", day: "2-digit",
  hour: "2-digit", minute: "2-digit", second: "2-digit", hourCycle: "h23",
});

// Only the first recorded state identifies creation. Edits and moves change updatedAt.
// Keep the original title for commands and editable fields.
export function withItemLabels(items) {
  const groups = Map.groupBy(items, item => item.kind + "/" + item.title);
  const hints = new Map();
  for (const group of groups.values()) {
    if (group.length < 2) continue;
    const byTime = Map.groupBy(group, item => createdAt.format(new Date(item.history[0].at)));
    for (const [time, records] of byTime) {
      records.sort((a, b) => a.history[0].revision - b.history[0].revision);
      records.forEach((item, index) => {
        const suffix = records.length > 1 ? "（同秒第 " + (index + 1) + " 筆）" : "";
        hints.set(item.id, time + " 建立" + suffix);
      });
    }
  }
  return items.map(item => {
    const createdLabel = hints.get(item.id);
    return { ...item, createdLabel, displayName: createdLabel ? item.title + " · " + createdLabel : item.title };
  });
}
