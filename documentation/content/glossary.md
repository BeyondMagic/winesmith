---
icon: lucide/book-a
---

# Glossary

Centralized definitions for domain, Wine, build-system, and engineering terminology. Terms defined at level-3 headings (`### Term`) are linked and displayed as tooltips on first mention across the documentation via `zensical-glossary`.

## Documentation and Governance

### Decision Record
<!-- zensical-glossary-aliases: ADR, ADRs, Architectural Decision Record, Decision Records -->

A document capturing an architectural, product, design, operational, security, social, or strategic decision, including context, constraints, considered alternatives, chosen approach, and consequences.

### Feature Record
<!-- zensical-glossary-aliases: Feature Records, Feature Specification, Feature Specifications -->

A specification document defining the context, benchmarks, user interaction flows, visual design, and implementation details for a user-facing or system feature.

### RFC 2119
<!-- zensical-glossary-aliases: RFC-2119, RFC2119 -->

A specification standard defining requirement levels for capitalized keywords: MUST, MUST NOT, REQUIRED, SHALL, SHALL NOT, SHOULD, SHOULD NOT, RECOMMENDED, MAY, and OPTIONAL.

### Conventional Commits
<!-- zensical-glossary-aliases: Conventional Commit, conventional commit, conventional commits -->

A structured commit message convention (`type(scope): description`) providing machine-readable version history and automated changelog generation.

### Semantic Versioning
<!-- zensical-glossary-aliases: SemVer, Semantic Version, semantic versioning -->

A software release versioning convention structured as `MAJOR.MINOR.PATCH`, distinguishing breaking changes, backward-compatible additions, and bug fixes.

### Practical Software Measurement
<!-- zensical-glossary-aliases: PSM -->

An information-driven measurement process that gives engineers and maintainers objective quantitative indicators of project progress and quality.

### ISO/IEC 15939
<!-- zensical-glossary-aliases: ISO 15939, ISO/IEC 15939:2017 -->

An international standard defining software and systems engineering measurement processes from information needs to quantitative indicators.

## Architecture and Modeling

### Data-Flow Diagram
<!-- zensical-glossary-aliases: DFD, DFDs, Data Flow Diagram, Data-Flow Diagrams -->

A visual model tracing how data moves through a system, mapping input ingestion, functional transformations, data stores, and emitted outputs across boundaries.

### Use-Case Diagram
<!-- zensical-glossary-aliases: Use-Case Diagrams, use-case diagram, use-case diagrams, Use Case, Use Cases -->

A visual model depicting interactions between external actors (users, CI systems, external services) and the discrete actions provided by the system.

### Functional Requirement
<!-- zensical-glossary-aliases: FR, Functional Requirements, functional requirement, functional requirements -->

A specification of a behavior, service, calculation, or concrete operation that the software system must perform.

### Non-Functional Requirement
<!-- zensical-glossary-aliases: NFR, Non-Functional Requirements, non-functional requirement, non-functional requirements -->

A specification of system-wide quality constraints, including performance, security, reliability, portability, and maintainability thresholds.

### Quality Factor
<!-- zensical-glossary-aliases: Quality Factors, quality factor, quality factors, Quality Attribute, Quality Attributes -->

An observable, measurable software quality attribute (such as survivability, supportability, safety, or evolvability) used to evaluate design trade-offs.

### Class Diagram
<!-- zensical-glossary-aliases: Class Diagrams, class diagram, class diagrams -->

A static structure diagram describing types, traits, interfaces, attributes, methods, and relationships in a system.

### Object Diagram
<!-- zensical-glossary-aliases: Object Diagrams, object diagram, object diagrams -->

A structural diagram depicting a snapshot of instantiated objects and their runtime relationships at a specific point in execution.

## Software Licensing and Distribution

### Permissive License
<!-- zensical-glossary-aliases: permissive license, permissive licenses, Permissive Licenses -->

An open-source license (such as MIT or Apache-2.0) that permits commercial use, modification, and proprietary distribution with attribution.

### Copyleft
<!-- zensical-glossary-aliases: copyleft, Copyleft License, copyleft license, copyleft licenses -->

A licensing rule (such as GPL or AGPL) requiring derivative works and modified versions to be distributed under equivalent open-source license terms.

### SPDX
<!-- zensical-glossary-aliases: SPDX Identifier, SPDX License Identifier, Software Package Data Exchange -->

A standardized registry of short license identifiers (such as `MIT`, `Apache-2.0`, or `AGPL-3.0-or-later`) used to express software licenses unambiguously.

### Compilation Output Exception
<!-- zensical-glossary-aliases: Output Exception, GCC-style Exception -->

An Additional Permission under Section 7 of GNU AGPLv3 clarifying that binaries, installers, wrapper scripts, lockfiles, and shell completions generated by running `winesmith` are not covered by AGPL-3.0.

## AI and Collaboration Guidelines

### Generative AI
<!-- zensical-glossary-aliases: GenAI, generative AI, AI tools -->

Large language models and automated assistants used to draft source code, documentation, test suites, or design artifacts under human supervision.

### Meat-Proxy
<!-- zensical-glossary-aliases: meat-proxy, meat proxy, meat-proxies -->

An anti-pattern where a human copy-pastes AI outputs or review comments without understanding, validating, or taking responsibility for the content.

## Design and User Experience

### Intuitive
<!-- zensical-glossary-aliases: intuitiveness, intuitive interface, intuitive design -->

A heuristic judgment of usability based on transferred domain knowledge, where interface patterns match a user's existing mental models.

### Interaction Paradigm
<!-- zensical-glossary-aliases: interaction paradigm, interaction paradigms, UX paradigm, UX paradigms -->

The conceptual model and grammar (such as CLI subcommands, declarative manifests, or structured pipelines) governing how users interact with a system.

### Progressive Disclosure
<!-- zensical-glossary-aliases: progressive disclosure -->

A design pattern that starts with minimal defaults and exposes advanced controls (target matrices, custom recipes, lockfiles) only when requested.

## Testing and Quality Assurance

### Test Pyramid
<!-- zensical-glossary-aliases: test pyramid, testing pyramid -->

A testing strategy favoring a broad base of fast unit tests, a middle layer of hermetically mocked integration tests, and a narrow top of live end-to-end tests.

### White-Box Testing
<!-- zensical-glossary-aliases: white-box testing, white box testing, structural testing -->

A verification method designed with visibility into internal module logic, branch conditions, and private data structures.

### Black-Box Testing
<!-- zensical-glossary-aliases: black-box testing, black box testing, behavioral testing -->

A verification method evaluating behavior strictly against external interfaces, CLI contracts, and exit codes without relying on internal implementation details.

### Continuous Integration
<!-- zensical-glossary-aliases: CI, continuous integration -->

The practice of automatically formatting, linting, testing, and validating builds on every commit or pull request.

### Static Analysis
<!-- zensical-glossary-aliases: static analysis, static code analysis, linter, linters -->

Automated inspection of source code without execution (such as `clippy`) to detect logic defects, unsafe patterns, and style violations.

## Wine, Build Toolchains, and Shell Domain

### Wine
<!-- zensical-glossary-aliases: WINE -->

A compatibility layer that translates Windows system calls into POSIX calls on Linux so Windows binaries execute natively without virtual machine overhead.

### WoW64
<!-- zensical-glossary-aliases: wow64, amd64-wow64, staging-amd64-wow64 -->

Wine's 64-bit translation mode allowing 32-bit Windows binaries to execute on a pure 64-bit Linux host without installing 32-bit Linux multilib libraries.

### Wine Prefix
<!-- zensical-glossary-aliases: wine prefix, Wine prefix, prefix, prefixes, WINEPREFIX -->

A directory containing a virtual Windows `drive_c`, registry hives (`system.reg`, `user.reg`), and `dosdevices/` drive mappings isolating one Windows build environment.

### Proton
<!-- zensical-glossary-aliases: Steam Proton, GE-Proton, compatdata -->

Valve's Wine-based compatibility distribution (and community builds like GE-Proton) that stores prefixes under a nested `pfx/` directory alongside Steam compatibility tooling.

### Runner
<!-- zensical-glossary-aliases: runner, runners, Wine Runner, Wine runner -->

A concrete Wine or Proton binary distribution managed or discovered by `winesmith` (Kron4ek portable builds, host system Wine, Steam Proton, or GE-Proton).

### Toolchain Recipe
<!-- zensical-glossary-aliases: toolchain recipe, toolchain recipes, recipe, recipes -->

A built-in or user-declared provisioning definition describing how to download, verify, unpack or install, and expose a Windows compiler, runtime, or packager inside a Wine prefix.

### Lockfile
<!-- zensical-glossary-aliases: lockfile, winesmith.lock -->

A committed TOML manifest (`winesmith.lock`) pinning exact resolved download URLs and SHA-256 digests for runners and toolchains to guarantee repeatable builds.

### Xvfb
<!-- zensical-glossary-aliases: xvfb, xvfb-run -->

The X Virtual Framebuffer display server, used on demand (`display = "xvfb"`) to satisfy Windows installers that require a graphical display handle in headless or CI environments.

### Nushell
<!-- zensical-glossary-aliases: nu, nushell -->

A structured-data shell supporting parse-time external command signatures (`extern --strict`), automatic structured output decoding (`@structured`), and argument-forwarding wrappers (`def --wrapped`).
