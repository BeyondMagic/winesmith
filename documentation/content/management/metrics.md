---
icon: lucide/chart-line
---

<!-- markdownlint-disable MD033 -->

# Project Measurement and Metrics

Following Practical Software Measurement and ISO/IEC 15939, this page tracks commit velocity, code churn, and contributor workload across repository history.

## Measurement scope and filters

Measurements cover repository commits starting on 2026-12-02 through `HEAD`:

| Contributor | Visual Identifier | Graph Series | Commit History |
| :--- | :--- | :--- | :--- |
| <img src="https://avatars.githubusercontent.com/u/51831435?v=4" width="24" height="24" style="border-radius: 50%; vertical-align: middle; margin-right: 6px;" alt="BeyondMagic avatar"> **BeyondMagic** | <span style="display:inline-block;width:12px;height:12px;border-radius:50%;background-color:#e91e63;vertical-align:middle;margin-right:4px;"></span> `#e91e63` | Series 1 (Pink) | [View Commits](https://github.com/BeyondMagic/winesmith/commits?author=BeyondMagic) |
| <img src="https://avatars.githubusercontent.com/in/15368?v=4" width="24" height="24" style="border-radius: 50%; vertical-align: middle; margin-right: 6px;" alt="github-actions[bot] avatar"> **github-actions[bot]** | <span style="display:inline-block;width:12px;height:12px;border-radius:50%;background-color:#2563eb;vertical-align:middle;margin-right:4px;"></span> `#2563eb` | Series 2 (Blue) | [View Commits](https://github.com/BeyondMagic/winesmith/commits?author=github-actions%5Bbot%5D) |

## Code activity and churn

These charts track weekly commit counts and line volume changes across milestones.

### Commit velocity

Counts commits submitted per contributor per ISO week.

```mermaid
--8<-- "management/commit-velocity.mmd"
```

### Code additions

Tracks lines added per author across commits.

```mermaid
--8<-- "management/code-additions.mmd"
```

### Code deletions

Tracks lines removed per author to measure refactoring and cleanup.

```mermaid
--8<-- "management/code-deletions.mmd"
```

## Workload and responsibility

This chart counts open and closed GitHub issues assigned to each contributor.

### Assigned issues by contributor

Displays active and closed issue counts per contributor.

```mermaid
--8<-- "management/assigned-issues.mmd"
```

## Automation strategy

GitHub Actions regenerates all Mermaid snippets under `documentation/snippets/management/` via `.github/scripts/update_metrics.py`:

1. Git history extraction parses `git log --numstat` to aggregate weekly commit counts and line diffs per author.
2. A deterministic color map binds each tracked handle to a fixed hex color across every chart.
3. On pushes to `master` or `main` and manual dispatch, `.github/workflows/metrics.yml` runs the script and commits updated snippets.
