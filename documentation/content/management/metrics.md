---
icon: lucide/chart-line
---

<!-- markdownlint-disable MD033 -->

# Project Measurement and Metrics

Software measurement connects project activities to objective decision-making. Following Practical Software Measurement and ISO/IEC 15939, this page tracks development velocity, code churn, and contributor workload.

## Measurement Scope and Filters

- **Start Date:** 2026-12-02
- **End Date:** Current (`HEAD`)

### Tracked Contributors

| Contributor | Visual Identifier | Graph Series | Commit History |
| :--- | :--- | :--- | :--- |
| <img src="https://avatars.githubusercontent.com/u/51831435?v=4" width="24" height="24" style="border-radius: 50%; vertical-align: middle; margin-right: 6px;" alt="BeyondMagic avatar"> **BeyondMagic** | <span style="display:inline-block;width:12px;height:12px;border-radius:50%;background-color:#e91e63;vertical-align:middle;margin-right:4px;"></span> `#e91e63` | Series 1 (Pink) | [View Commits](https://github.com/BeyondMagic/winesmith/commits?author=BeyondMagic) |
| <img src="https://avatars.githubusercontent.com/in/15368?v=4" width="24" height="24" style="border-radius: 50%; vertical-align: middle; margin-right: 6px;" alt="github-actions[bot] avatar"> **github-actions[bot]** | <span style="display:inline-block;width:12px;height:12px;border-radius:50%;background-color:#2563eb;vertical-align:middle;margin-right:4px;"></span> `#2563eb` | Series 2 (Blue) | [View Commits](https://github.com/BeyondMagic/winesmith/commits?author=github-actions%5Bbot%5D) |

## Code Activity and Churn

These measures track commit cadence and line volume changes across repository milestones.

### Commit Velocity

Measures the number of commits submitted by each contributor per ISO week.

```mermaid
--8<-- "management/commit-velocity.mmd"
```

### Code Additions

Measures new lines introduced by each author over the observation window.

```mermaid
--8<-- "management/code-additions.mmd"
```

### Code Deletions

Measures lines removed by each author alongside additions to track refactoring and cleanup.

```mermaid
--8<-- "management/code-deletions.mmd"
```

## Workload and Responsibility

This section monitors issue assignment across contributors.

### Assigned Issues by Contributor

Measures active and closed issue counts per contributor.

```mermaid
--8<-- "management/assigned-issues.mmd"
```

## Automation Strategy

Metrics snippets under `documentation/snippets/management/` are generated automatically by `.github/scripts/update_metrics.py` during CI and scheduled metric workflow runs:

1. **Git Data Extraction:** Parses `git log --numstat` across repository history to aggregate weekly commit counts and line diffs per author.
2. **Deterministic Styling:** Maps each tracked handle to a fixed hex color across all Mermaid charts.
3. **CI Pipeline Integration:** Regenerates Mermaid snippets automatically on push via `.github/workflows/metrics.yml`.
