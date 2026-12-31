//! # check — unified validation gate
//!
//! Runs every validator and cross-file arm the config enables and emits a
//! single aggregated `CheckOutcome` envelope. Each finding's `slug` attributes
//! it to the arm that produced it.
//!
//! `--since <git-ref>` restricts file-local checks to changed files. A changed
//! configuration revalidates every surface; cross-file checks run in full.
//!
//! ## What this module refuses to do
//!
//! - Never run a validator whose config section is absent — it surfaces
//!   in `skipped` instead, so the consumer knows the absence is explicit.
//! - Never mutate any file. The check is read-only.
//! - Never spawn a subprocess but git, and git only to ask which files are
//!   the project's: `git diff --name-only -z --relative <ref>` under `--since`,
//!   and `git ls-files` for the nested `CLAUDE.md` set and, once a rule's
//!   `paths:` scopes it or a skill's drops a trailing `/**`, for every file.
//!   `git check-ignore` tells a hook's script an install makes from a lost one.
//!   Past a budget, `[validate] budget_base` reads the instructions of the
//!   commit `HEAD` left that ref at (`departure`).
//!   The first and the last failing are an error, because the caller or the
//!   configuration named a ref to answer from; a listing
//!   failing declares what it answers unmeasured in `skipped` and reads the
//!   rest, because a tarball export or a container with dubious ownership
//!   still has a root memory file and rules to check.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::always_loaded::MemberKind;
use crate::config::{CONFIG_FILE_NAME, Config};
use crate::envelope::{Finding, Location, Severity, SkippedRule};
use crate::error::{Error, Result};
use crate::git;
use crate::policy::{PermissionAuditor, PermissionFindingKind};
use crate::validate::path_globs::{
    self, DroppingPaths, PathsReachAuditor, PathsReadingAuditor, ProjectFiles, ScopedPaths,
};
use crate::validate::{
    AgentValidator, OutputStyleValidator, RuleValidator, SettingsScope, SettingsValidator,
    SkillValidator, SurfaceValidator, hook_scripts,
};

/// Aggregate result of running every enabled validator.
#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct CheckOutcome {
    /// Findings sorted by (severity, slug, path) for deterministic output.
    pub findings: Vec<Finding>,
    /// Slugs of validators that actually ran.
    pub run: Vec<String>,
    /// Validators that were not run, with the reason.
    pub skipped: Vec<SkippedRule>,
    /// Count of surface and evidence scans — a file more than one
    /// validator reads counts once per reader.
    pub files_scanned: usize,
}

pub struct ProjectChecker<'a> {
    config: &'a Config,
    working_dir: &'a Path,
    since: Option<&'a str>,
    unattended: bool,
}

impl<'a> ProjectChecker<'a> {
    pub fn new(config: &'a Config, working_dir: &'a Path) -> Self {
        Self {
            config,
            working_dir,
            since: None,
            unattended: false,
        }
    }

    pub fn with_since(mut self, since: &'a str) -> Self {
        self.since = Some(since);
        self
    }

    /// Declare an unattended context — a push gate, CI. Advisory staleness
    /// then gates only where the entry declares the re-measurement clearable
    /// in the same sitting.
    pub fn with_unattended(mut self) -> Self {
        self.unattended = true;
        self
    }

    pub fn run(&self) -> Result<CheckOutcome> {
        let mut findings: Vec<Finding> = Vec::new();
        let mut run: Vec<String> = Vec::new();
        let mut skipped: Vec<SkippedRule> = Vec::new();
        let mut files_scanned = 0usize;
        let changed = self.changed_files()?;

        self.run_surface_validator::<RuleValidator<'_>>(
            &changed,
            &mut findings,
            &mut run,
            &mut skipped,
            &mut files_scanned,
        )?;
        self.run_surface_validator::<SkillValidator<'_>>(
            &changed,
            &mut findings,
            &mut run,
            &mut skipped,
            &mut files_scanned,
        )?;
        self.run_surface_validator::<AgentValidator<'_>>(
            &changed,
            &mut findings,
            &mut run,
            &mut skipped,
            &mut files_scanned,
        )?;
        self.run_surface_validator::<OutputStyleValidator<'_>>(
            &changed,
            &mut findings,
            &mut run,
            &mut skipped,
            &mut files_scanned,
        )?;
        self.run_settings_validator(
            &changed,
            &mut findings,
            &mut run,
            &mut skipped,
            &mut files_scanned,
        )?;
        self.run_hook_scripts(&mut findings, &mut run, &mut skipped);
        self.run_evidence(&mut findings, &mut run, &mut skipped, &mut files_scanned)?;
        self.run_governs(&mut findings, &mut run, &mut skipped)?;
        self.run_paths_reading(&mut findings, &mut run, &mut skipped)?;
        self.run_paths_reach(&mut findings, &mut run, &mut skipped)?;
        self.run_agent_preload(&mut findings, &mut run, &mut skipped)?;
        self.run_advisories(&mut findings, &mut run, &mut skipped)?;
        self.run_permissions_audit(&changed, &mut findings, &mut run, &mut skipped)?;
        self.run_floor_sandbox(&mut findings, &mut run, &mut skipped);
        self.run_always_loaded(&mut findings, &mut run, &mut skipped)?;
        self.run_first_read(&mut findings, &mut run, &mut skipped)?;

        findings.sort_by(|a, b| {
            a.severity
                .rank()
                .cmp(&b.severity.rank())
                .then(a.slug.cmp(&b.slug))
                .then(a.location.path.as_path().cmp(b.location.path.as_path()))
        });
        // Arms overlap: the evidence arm reads the union of the surface globs
        // and the governs arm re-reads the rules. Each names what it could not
        // read, because which arms a project enables is its own choice and a
        // file nobody reports is the silence this gate exists to break. The
        // same defect at the same place is still one defect.
        let mut seen = HashSet::new();
        findings.retain(|f| {
            seen.insert((
                f.slug.clone(),
                f.location.path.clone(),
                f.location.line,
                f.message.clone(),
            ))
        });

        run.sort();
        skipped.sort_by(|a, b| a.slug.cmp(&b.slug));

        Ok(CheckOutcome {
            findings,
            run,
            skipped,
            files_scanned,
        })
    }

    fn changed_files(&self) -> Result<Option<HashSet<PathBuf>>> {
        let Some(since) = self.since else {
            return Ok(None);
        };
        // `-z`: without it git quotes any path outside ASCII as octal escapes,
        // so a changed `.claude/rules/한글.md` never equals the candidate the
        // gate discovered and a windowed run reports clean over a file it
        // never opened.
        // `--relative`: a config below the git top level — `apps/web/harness.toml`
        // in a monorepo — is answered from the repository root otherwise, and
        // `apps/web/CLAUDE.md` never equals the candidate `CLAUDE.md` the gate
        // discovered from its own directory. Scanned nothing, reported clean.
        let listed = git::listed_paths(
            self.working_dir,
            &["diff", "--name-only", "-z", "--relative", since],
        )
        .map_err(|git::Failure(message)| Error::CheckGitFailure { message })?;
        if listed.contains(&self.working_dir.join(CONFIG_FILE_NAME)) {
            return Ok(None);
        }
        // An ignored local config still supplies the policy being validated.
        let untracked_config = git::listed_paths(
            self.working_dir,
            &["ls-files", "-z", "--others", "--", CONFIG_FILE_NAME],
        )
        .map_err(|git::Failure(message)| Error::CheckGitFailure { message })?;
        if !untracked_config.is_empty() {
            return Ok(None);
        }
        Ok(Some(listed.into_iter().collect()))
    }

    /// Every nested memory file the project owns: each `CLAUDE.md`, and each
    /// `AGENTS.md` where the project reads `AGENTS.md` at all and its
    /// directory holds no `CLAUDE.md` of its own, which loads in its place.
    ///
    /// Claude Code loads a nested memory file when work happens under its
    /// directory, so its claims are as live as the root's — but a walk over
    /// the tree would also read the one a vendored package ships under
    /// `node_modules`, and resolve its paths against this project: a Blocker
    /// about a file nobody here wrote. Which files are the project's own is
    /// `git::owned_files`' answer.
    fn nested_memory_files(&self) -> Result<Vec<PathBuf>> {
        use crate::always_loaded::{AGENTS_MEMORY_NAMES, CLAUDE_MEMORY_NAMES};
        let patterns: &[&str] = if crate::always_loaded::project_reads_agents_md(self.working_dir) {
            &[":(glob)**/CLAUDE.md", ":(glob)**/AGENTS.md"]
        } else {
            &[":(glob)**/CLAUDE.md"]
        };
        let owned = git::owned_files(self.working_dir, patterns)
            .map_err(|git::Failure(message)| Error::CheckGitFailure { message })?;
        let listed: HashSet<&Path> = owned.iter().map(PathBuf::as_path).collect();
        let shadowed = |path: &Path| {
            AGENTS_MEMORY_NAMES.iter().any(|name| {
                let name = Path::new(name);
                path.ends_with(name)
                    && path
                        .ancestors()
                        .nth(name.components().count())
                        .is_some_and(|dir| {
                            CLAUDE_MEMORY_NAMES
                                .iter()
                                .any(|claude| listed.contains(dir.join(claude).as_path()))
                        })
            })
        };
        let kept = owned
            .iter()
            .filter(|path| !shadowed(path))
            .cloned()
            .collect();
        Ok(kept)
    }

    fn passes_filter(&self, path: &Path, changed: &Option<HashSet<PathBuf>>) -> bool {
        match changed {
            Some(set) => set.contains(path),
            None => true,
        }
    }

    fn discover_glob(&self, pattern: &str) -> Result<Vec<PathBuf>> {
        // The project's own path is a literal, not a pattern: `glob_root`
        // escapes it so a checkout under `repo [backup]` scans its files
        // rather than reporting a clean gate over nothing.
        let s = crate::glob_root::rooted(self.working_dir, pattern)?;
        // Surface glob failures rather than truncating to an empty list — a
        // dropped traversal error (permissions, symlink loop) would make a
        // validator falsely report clean on files it never scanned.
        let mut out = Vec::new();
        for entry in glob::glob(&s).map_err(|e| Error::IoFailure {
            path: self.working_dir.join(pattern),
            source: std::io::Error::new(std::io::ErrorKind::InvalidInput, format!("glob: {e}")),
        })? {
            out.push(entry.map_err(|e| Error::IoFailure {
                path: e.path().to_path_buf(),
                source: e.into(),
            })?);
        }
        Ok(out)
    }

    /// Run one [`SurfaceValidator`] over the files its glob covers.
    ///
    /// Every glob-driven validator shares this body — the skipped-vs-ran
    /// contract, the `--since` filter, and the scanned-file count are stated
    /// once, so an artifact class added later cannot diverge from the others
    /// on any of them.
    fn run_surface_validator<V: SurfaceValidator<'a>>(
        &self,
        changed: &Option<HashSet<PathBuf>>,
        findings: &mut Vec<Finding>,
        run: &mut Vec<String>,
        skipped: &mut Vec<SkippedRule>,
        files_scanned: &mut usize,
    ) -> Result<()> {
        let Some(policy) = V::policy(self.config) else {
            skipped.push(SkippedRule {
                slug: V::SLUG.into(),
                reason: format!("no [{}] section", V::SLUG),
            });
            return Ok(());
        };
        let validator = V::build(policy);
        for path in &self.discover_glob(V::GLOB)? {
            if !self.passes_filter(path, changed) {
                continue;
            }
            *files_scanned += 1;
            findings.extend(validator.validate_path(path));
        }
        run.push(V::SLUG.into());
        Ok(())
    }

    fn run_settings_validator(
        &self,
        changed: &Option<HashSet<PathBuf>>,
        findings: &mut Vec<Finding>,
        run: &mut Vec<String>,
        skipped: &mut Vec<SkippedRule>,
        files_scanned: &mut usize,
    ) -> Result<()> {
        // The project settings and its local override are independent files
        // with independent `--since` filter status. Check each on its own —
        // a change to `settings.local.json` alone must NOT be masked by
        // `settings.json` being absent from the diff.
        let project = self.working_dir.join(".claude/settings.json");
        let local = self.working_dir.join(".claude/settings.local.json");
        let mut considered = false;
        if project.is_file() {
            considered = true;
            if self.passes_filter(&project, changed) {
                findings.extend(
                    SettingsValidator::new().validate_file(&project, SettingsScope::Project),
                );
                *files_scanned += 1;
            }
        }
        if local.is_file() {
            considered = true;
            if self.passes_filter(&local, changed) {
                findings
                    .extend(SettingsValidator::new().validate_file(&local, SettingsScope::Local));
                *files_scanned += 1;
            }
        }
        if considered {
            run.push("validate.settings".into());
        } else {
            skipped.push(SkippedRule {
                slug: "validate.settings".into(),
                reason: ".claude/settings.json not present".into(),
            });
        }
        Ok(())
    }

    /// Every script of the project that a hook in the settings files runs is
    /// there and can run (`hook_scripts`). Where git cannot say whether an
    /// absent one is ignored, the arm is declared unmeasured. Ignores `--since`:
    /// a deleted script is what breaks a settings file left as it was. Counts
    /// nothing into `files_scanned`.
    fn run_hook_scripts(
        &self,
        findings: &mut Vec<Finding>,
        run: &mut Vec<String>,
        skipped: &mut Vec<SkippedRule>,
    ) {
        let files = [".claude/settings.json", ".claude/settings.local.json"]
            .map(|name| self.working_dir.join(name));
        // One that is there and cannot be read is `validate.settings`' finding.
        let settings: Vec<(&PathBuf, serde_json::Value)> = files
            .iter()
            .filter_map(|file| {
                let text = std::fs::read_to_string(file).ok()?;
                Some((file, serde_json::from_str(&text).ok()?))
            })
            .collect();
        let mut unjudged = settings
            .is_empty()
            .then(|| "no settings file to read".to_string());
        for (file, settings) in &settings {
            match hook_scripts::audit(settings, file, self.working_dir) {
                Ok(found) => findings.extend(found),
                Err(git::Failure(message)) => unjudged = Some(message),
            }
        }
        match unjudged {
            None => run.push("hook-scripts".into()),
            Some(reason) => skipped.push(SkippedRule {
                slug: "hook-scripts".into(),
                reason,
            }),
        }
    }

    /// Every claim the surfaces and the memory files make about the project
    /// still holds. Ignores `--since`: a change to a cited file is what breaks a
    /// claim in an unchanged document.
    fn run_evidence(
        &self,
        findings: &mut Vec<Finding>,
        run: &mut Vec<String>,
        skipped: &mut Vec<SkippedRule>,
        files_scanned: &mut usize,
    ) -> Result<()> {
        if self.config.evidence.is_none() {
            skipped.push(SkippedRule {
                slug: "evidence".into(),
                reason: "no [evidence] section".into(),
            });
            return Ok(());
        }
        // Every surface this gate validates for shape: a file checked for
        // frontmatter and budget while its claims went unchecked reads as
        // verified. The globs are the validators' own, so the set a file is
        // shape-checked in is the set its claims are resolved in;
        // `check_reads_a_claim_from_every_shape_validated_surface` holds
        // this list to the validators `run` dispatches.
        //
        // The project memory files the runtime reads at launch are
        // unconditional. The nested set comes from git, and a git that
        // cannot answer — no repository, dubious ownership — leaves that set
        // declared unmeasured rather than the gate unrun.
        let mut memory = crate::always_loaded::memory_files(self.working_dir);
        match self.nested_memory_files() {
            Ok(nested) => memory.extend(nested),
            Err(Error::CheckGitFailure { message }) => skipped.push(SkippedRule {
                slug: "evidence.nested-memory".into(),
                reason: message,
            }),
            Err(e) => return Err(e),
        }
        let mut candidates = memory.clone();
        for glob in [
            <RuleValidator as SurfaceValidator>::GLOB,
            <SkillValidator as SurfaceValidator>::GLOB,
            <AgentValidator as SurfaceValidator>::GLOB,
            <OutputStyleValidator as SurfaceValidator>::GLOB,
        ] {
            candidates.extend(self.discover_glob(glob)?);
        }
        // `.claude/rules/CLAUDE.md` is a rule and a memory file; read once.
        candidates.sort();
        candidates.dedup();
        let excludes = crate::always_loaded::Excludes::read(self.working_dir)?;
        for path in &candidates {
            if !path.is_file() {
                continue;
            }
            // The runtime's own skip list: a memory file it never loads makes
            // no claim, whatever the tree holds. Skills, agents and output styles
            // are not memory files, and no exclude reaches them.
            let rule = path.strip_prefix(self.working_dir).is_ok_and(|relative| {
                <RuleValidator as SurfaceValidator>::covers(&relative.to_string_lossy())
            });
            let kind = if rule {
                Some(MemberKind::Rule)
            } else {
                memory.contains(path).then_some(MemberKind::Memory)
            };
            if kind.is_some_and(|kind| excludes.matches(path, kind)) {
                continue;
            }
            *files_scanned += 1;
            let text = match crate::validate::read_text(path) {
                Ok(text) => text,
                Err(finding) => {
                    findings.push(finding);
                    continue;
                }
            };
            findings.extend(crate::evidence::verify_text(&text, path, self.working_dir));
        }
        run.push("evidence".into());
        Ok(())
    }

    /// Every declared `governs.live_truth` still exists in the tree. Shape
    /// findings stay with the rule validator (one defect, one reporter);
    /// this arm asks only the question that needs the tree.
    ///
    /// Deliberately ignores `--since`: the
    /// defect is created by a change to a declared TRUTH, not to the rule
    /// that declares it, so filtering rules by the diff window lets a
    /// deleted truth slip through as a false negative. The full sweep reads
    /// only the rules directory and is cheap; it also counts nothing into
    /// `files_scanned`, which tallies surface and evidence scans.
    fn run_governs(
        &self,
        findings: &mut Vec<Finding>,
        run: &mut Vec<String>,
        skipped: &mut Vec<SkippedRule>,
    ) -> Result<()> {
        if self
            .config
            .validate
            .as_ref()
            .and_then(|v| v.rules.as_ref())
            .is_none()
        {
            skipped.push(SkippedRule {
                slug: "governs".into(),
                reason: "no [validate.rules] section".into(),
            });
            return Ok(());
        }
        let auditor = crate::governs::GovernsAuditor::new(self.working_dir);
        for path in &self.discover_glob(<RuleValidator as SurfaceValidator>::GLOB)? {
            let content = match crate::validate::read_text(path) {
                Ok(content) => content,
                Err(finding) => {
                    findings.push(finding);
                    continue;
                }
            };
            findings.extend(auditor.audit_rule(&content, path));
        }
        run.push("governs".into());
        Ok(())
    }

    /// Every rule and skill `paths:` covers the same project files with a
    /// trailing `/**` dropped as written. Shape findings stay with
    /// the validators; this arm asks only the question that needs the
    /// project's files, which `git::owned_files` answers once a value drops a
    /// `/**`. When git cannot, the arm is declared unmeasured in `skipped`, as
    /// the nested memory set is. Ignores `--since` as governs does: a
    /// directory added anywhere can part the readings of an unchanged rule.
    /// Counts nothing into `files_scanned`.
    fn run_paths_reading(
        &self,
        findings: &mut Vec<Finding>,
        run: &mut Vec<String>,
        skipped: &mut Vec<SkippedRule>,
    ) -> Result<()> {
        let validate = self.config.validate.as_ref();
        let mut globs = Vec::new();
        if validate.and_then(|v| v.rules.as_ref()).is_some() {
            globs.push(<RuleValidator as SurfaceValidator>::GLOB);
        }
        if validate.and_then(|v| v.skills.as_ref()).is_some() {
            globs.push(<SkillValidator as SurfaceValidator>::GLOB);
        }
        if globs.is_empty() {
            skipped.push(SkippedRule {
                slug: "paths-reading".into(),
                reason: "no [validate.rules] or [validate.skills] section".into(),
            });
            return Ok(());
        }
        let mut dropping = Vec::new();
        for glob in globs {
            for path in &self.discover_glob(glob)? {
                if let Ok(content) = crate::validate::read_text(path) {
                    dropping.extend(DroppingPaths::read(&content, path));
                }
            }
        }
        if !dropping.is_empty() {
            let files = match self.project_files() {
                Ok(files) => files,
                Err(git::Failure(message)) => {
                    skipped.push(SkippedRule {
                        slug: "paths-reading".into(),
                        reason: format!("the project's files are unlisted: {message}"),
                    });
                    return Ok(());
                }
            };
            let auditor = PathsReadingAuditor::new(files, self.paths_severity());
            findings.extend(dropping.iter().filter_map(|paths| auditor.audit(paths)));
        }
        run.push("paths-reading".into());
        Ok(())
    }

    /// Every piece of a rule's `paths:` reaches a project file. Shares the
    /// rule validator's gate and glob and leaves shape to it, as governs
    /// does, and lists the project only once a rule's `paths:` scopes it.
    /// When git cannot list it, the arm is declared unmeasured in `skipped`,
    /// as `paths-reading` is. Ignores `--since`: a file removed anywhere
    /// leaves an unchanged rule's glob matching nothing. Counts nothing into
    /// `files_scanned`.
    fn run_paths_reach(
        &self,
        findings: &mut Vec<Finding>,
        run: &mut Vec<String>,
        skipped: &mut Vec<SkippedRule>,
    ) -> Result<()> {
        if self
            .config
            .validate
            .as_ref()
            .and_then(|v| v.rules.as_ref())
            .is_none()
        {
            skipped.push(SkippedRule {
                slug: "paths-reach".into(),
                reason: "no [validate.rules] section".into(),
            });
            return Ok(());
        }
        let mut scoped = Vec::new();
        for path in &self.discover_glob(<RuleValidator as SurfaceValidator>::GLOB)? {
            if let Ok(content) = crate::validate::read_text(path) {
                scoped.extend(ScopedPaths::read(&content, path));
            }
        }
        if !scoped.is_empty() {
            let files = match self.project_files() {
                Ok(files) => files,
                Err(git::Failure(message)) => {
                    skipped.push(SkippedRule {
                        slug: "paths-reach".into(),
                        reason: format!("the project's files are unlisted: {message}"),
                    });
                    return Ok(());
                }
            };
            let auditor = PathsReachAuditor::new(ProjectFiles::new(&files), self.paths_severity());
            findings.extend(scoped.iter().flat_map(|paths| auditor.audit(paths)));
        }
        run.push("paths-reach".into());
        Ok(())
    }

    /// What a first read of each project file puts in a session within
    /// `[validate.rules] max_first_read_chars` (`first_read`). Where git
    /// cannot list the project, or an instruction a read loads cannot be
    /// read — a rule's scope the validators report, a memory file linking out
    /// of the repository or to nothing — the arm is declared unmeasured in
    /// `skipped`; where the past `budget_base` names cannot be, the run fails
    /// (`departure`). Ignores `--since`: a change to one rule moves the load of
    /// every file it reaches. Counts nothing into `files_scanned`.
    fn run_first_read(
        &self,
        findings: &mut Vec<Finding>,
        run: &mut Vec<String>,
        skipped: &mut Vec<SkippedRule>,
    ) -> Result<()> {
        let Some(max_chars) = self
            .config
            .validate
            .as_ref()
            .and_then(|v| v.rules.as_ref())
            .and_then(|rules| rules.max_first_read_chars)
        else {
            skipped.push(SkippedRule {
                slug: "first-read".into(),
                reason: "no max_first_read_chars in [validate.rules]".into(),
            });
            return Ok(());
        };
        let files = match self.project_files() {
            Ok(files) => files,
            Err(git::Failure(message)) => {
                skipped.push(SkippedRule {
                    slug: "first-read".into(),
                    reason: format!("the project's files are unlisted: {message}"),
                });
                return Ok(());
            }
        };
        let base = self.budget_base();
        match crate::first_read::over_budget(self.working_dir, &files, max_chars, base) {
            Ok(over) => findings.extend(over),
            Err(
                e @ (Error::ConfigInvalid { .. }
                | Error::ValidateFrontmatterMalformed { .. }
                | Error::IoFailure { .. }),
            ) => {
                skipped.push(SkippedRule {
                    slug: "first-read".into(),
                    reason: format!("the instructions a read loads are unresolved: {e}"),
                });
                return Ok(());
            }
            Err(e) => return Err(e),
        }
        run.push("first-read".into());
        Ok(())
    }

    /// What a `paths:` the project's files put in question costs.
    fn paths_severity(&self) -> Severity {
        match self
            .config
            .validate
            .as_ref()
            .is_some_and(|v| v.strict_paths)
        {
            true => Severity::Major,
            false => Severity::Minor,
        }
    }

    fn budget_base(&self) -> Option<&str> {
        let validate = self.config.validate.as_ref()?;
        validate.budget_base.as_deref()
    }

    /// The project's files, project-relative and written with `/`: what
    /// `git::owned_files` lists that is a file on disk — the listing names a
    /// submodule and a nested repository by their directory and keeps a
    /// tracked file deleted from the tree, and none is a file Claude Code
    /// reads — less a file whose path holds a line terminator, which no
    /// reading of `paths:` answers for (`path_globs::is_answerable`).
    ///
    /// A file below a link to a directory of the project is listed by its name
    /// through the link as well: git lists the link alone, and a session can
    /// open the file, and a rule scope it, by either name. A name through a
    /// second link is left out.
    fn project_files(&self) -> std::result::Result<Vec<String>, git::Failure> {
        let mut files = Vec::new();
        let mut links = Vec::new();
        for path in git::owned_files(self.working_dir, &[])? {
            let Ok(meta) = std::fs::symlink_metadata(&path) else {
                continue;
            };
            let name = path.strip_prefix(self.working_dir).ok();
            let Some(name) = name.and_then(Path::to_str) else {
                continue;
            };
            if meta.is_dir() || !path_globs::is_answerable(name) {
                continue;
            }
            if meta.is_symlink() && path.is_dir() {
                links.push((name.to_string(), path.canonicalize()));
            }
            files.push(name.to_string());
        }
        let root = self.working_dir.canonicalize();
        let mut through_links = Vec::new();
        for (link, target) in &links {
            let (Ok(root), Ok(target)) = (&root, target) else {
                continue;
            };
            let Ok(target) = target.strip_prefix(root) else {
                continue;
            };
            through_links.extend(files.iter().filter_map(|file| {
                let below = Path::new(file).strip_prefix(target).ok()?.to_str()?;
                Some(format!("{link}/{below}"))
            }));
        }
        files.extend(through_links);
        Ok(files)
    }

    /// Every project skill an agent preloads can be preloaded. Shares the
    /// agent validator's gate and glob, and ignores `--since` as the governs
    /// arm does: the agent and the skill it names are two files, and a change
    /// to the skill alone is what turns a clean agent into a finding. Counts
    /// nothing into `files_scanned`.
    fn run_agent_preload(
        &self,
        findings: &mut Vec<Finding>,
        run: &mut Vec<String>,
        skipped: &mut Vec<SkippedRule>,
    ) -> Result<()> {
        if self
            .config
            .validate
            .as_ref()
            .and_then(|v| v.agents.as_ref())
            .is_none()
        {
            skipped.push(SkippedRule {
                slug: "agent-preload".into(),
                reason: "no [validate.agents] section".into(),
            });
            return Ok(());
        }
        for path in &self.discover_glob(<AgentValidator as SurfaceValidator>::GLOB)? {
            if let Ok(content) = crate::validate::read_text(path) {
                findings.extend(crate::validate::agents::audit_preload(&content, path));
            }
        }
        run.push("agent-preload".into());
        Ok(())
    }

    /// Every declared advisory's recorded evidence still describes its
    /// inputs. Ignores `--since` for the same reason the governs arm does:
    /// staleness is created by a change to a declared input, not to the
    /// baseline file, and the digests already answer the windowed question
    /// exactly. Counts nothing into `files_scanned`.
    fn run_advisories(
        &self,
        findings: &mut Vec<Finding>,
        run: &mut Vec<String>,
        skipped: &mut Vec<SkippedRule>,
    ) -> Result<()> {
        let Some(cfg) = self.config.evidence.as_ref() else {
            skipped.push(SkippedRule {
                slug: "advisory".into(),
                reason: "no [evidence] section".into(),
            });
            return Ok(());
        };
        let auditor =
            crate::evidence::advisory::AdvisoryAuditor::new(self.working_dir, cfg, self.unattended);
        findings.extend(auditor.audit()?);
        run.push("advisory".into());
        Ok(())
    }

    fn run_permissions_audit(
        &self,
        changed: &Option<HashSet<PathBuf>>,
        findings: &mut Vec<Finding>,
        run: &mut Vec<String>,
        skipped: &mut Vec<SkippedRule>,
    ) -> Result<()> {
        let Some(policy_cfg) = self.config.policy.as_ref() else {
            skipped.push(SkippedRule {
                slug: "policy.permissions".into(),
                reason: "no [policy] section".into(),
            });
            return Ok(());
        };
        let Some(perms_policy) = policy_cfg.permissions.as_ref() else {
            skipped.push(SkippedRule {
                slug: "policy.permissions".into(),
                reason: "no [policy.permissions] section".into(),
            });
            return Ok(());
        };
        let settings_path = self.working_dir.join(".claude/settings.json");
        if !settings_path.is_file() {
            skipped.push(SkippedRule {
                slug: "policy.permissions".into(),
                reason: ".claude/settings.json not present".into(),
            });
            return Ok(());
        }
        if !self.passes_filter(&settings_path, changed) {
            run.push("policy.permissions".into());
            return Ok(());
        }
        // Settings this cannot read as JSON are `validate.settings`' finding,
        // not a reason for this arm to guess at a permission set — and not a
        // reason to abandon the arms that have not run yet. What it could not
        // judge is recorded where a reader looks for it.
        let Some(v) = std::fs::read_to_string(&settings_path)
            .ok()
            .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
        else {
            skipped.push(SkippedRule {
                slug: "policy.permissions".into(),
                reason: ".claude/settings.json is not readable JSON".into(),
            });
            return Ok(());
        };
        let allow: Vec<String> = v
            .pointer("/permissions/allow")
            .and_then(|x| x.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default();
        let ask: Vec<String> = v
            .pointer("/permissions/ask")
            .and_then(|x| x.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default();
        let deny: Vec<String> = v
            .pointer("/permissions/deny")
            .and_then(|x| x.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default();
        let perm_findings = PermissionAuditor::new(perms_policy, &allow, &ask, &deny)?.audit();
        for pf in &perm_findings {
            findings.push(Finding {
                slug: match pf.kind {
                    PermissionFindingKind::MissingBaselineDeny => {
                        "permission-missing-baseline-deny".into()
                    }
                    PermissionFindingKind::ContradictoryRule => {
                        "permission-contradictory-rule".into()
                    }
                },
                severity: Severity::Major,
                location: Location::file(settings_path.clone()),
                message: pf.message.clone(),
                hint: Some(
                    "regenerate from the canonical profiles: run `harnex policy permissions \
                     generate` and copy its `data` under `permissions` in .claude/settings.json. \
                     The profiles come from `[policy.permissions] profiles` in harness.toml — \
                     the subcommand takes no arguments."
                        .into(),
                ),
            });
        }
        run.push("policy.permissions".into());
        Ok(())
    }

    /// Every path the floor freezes is one the Bash sandbox refuses to write
    /// (`guard::floor::sandbox`).
    ///
    /// Ignores `--since`: the projection breaks when either of its two files
    /// moves — a path added to `[guard.floor]` as much as an entry dropped from
    /// the settings — and reading both costs two reads.
    fn run_floor_sandbox(
        &self,
        findings: &mut Vec<Finding>,
        run: &mut Vec<String>,
        skipped: &mut Vec<SkippedRule>,
    ) {
        let Some(floor) = self.config.guard.as_ref().and_then(|g| g.floor.as_ref()) else {
            skipped.push(SkippedRule {
                slug: "guard.floor".into(),
                reason: "no [guard.floor] section".into(),
            });
            return;
        };
        let settings_path = self.working_dir.join(".claude/settings.json");
        // An absent file hands the sandbox no entries. One that is present and
        // unreadable is `validate.settings`' finding; this arm records that it
        // could not judge rather than guessing at an empty list.
        let settings = if settings_path.is_file() {
            let Some(settings) = std::fs::read_to_string(&settings_path)
                .ok()
                .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
            else {
                skipped.push(SkippedRule {
                    slug: "guard.floor".into(),
                    reason: ".claude/settings.json is not readable JSON".into(),
                });
                return;
            };
            settings
        } else {
            serde_json::Value::Null
        };
        let deny_write: Vec<&str> = settings
            .pointer("/sandbox/filesystem/denyWrite")
            .and_then(|v| v.as_array())
            .map(|entries| entries.iter().filter_map(|e| e.as_str()).collect())
            .unwrap_or_default();
        for entry in crate::guard::floor::sandbox::uncovered(
            crate::guard::floor::floor_entries(&floor.protected_paths),
            &deny_write,
        ) {
            findings.push(Finding {
                slug: "floor-sandbox-uncovered".into(),
                severity: Severity::Major,
                location: Location::file(settings_path.clone()),
                message: format!(
                    "`{entry}` is frozen by the floor, and no `sandbox.filesystem.denyWrite` \
                     entry covers it — a sandboxed Bash command can still write it"
                ),
                hint: Some(format!(
                    "add \"{}\" to `sandbox.filesystem.denyWrite` in .claude/settings.json. \
                     The sandbox enforces it on every process a command starts, and it does \
                     nothing where the sandbox is off. A `[guard.floor]` with no \
                     Edit|Write|MultiEdit floor hook wired freezes nothing, and belongs out of \
                     harness.toml instead.",
                    crate::guard::floor::sandbox::deny_write_entry(entry)
                )),
            });
        }
        run.push("guard.floor".into());
    }

    /// The whole always-loaded set within `[validate.always_loaded]
    /// max_chars`, and each import it counts under both readings. Ignores
    /// `--since`: every member is part of one sum, so a change anywhere moves
    /// it.
    fn run_always_loaded(
        &self,
        findings: &mut Vec<Finding>,
        run: &mut Vec<String>,
        skipped: &mut Vec<SkippedRule>,
    ) -> Result<()> {
        let Some(policy) = self
            .config
            .validate
            .as_ref()
            .and_then(|v| v.always_loaded.as_ref())
        else {
            skipped.push(SkippedRule {
                slug: "validate.always_loaded".into(),
                reason: "no [validate.always_loaded] section".into(),
            });
            return Ok(());
        };
        let loaded = crate::always_loaded::resolve(self.working_dir)?;
        findings.extend(crate::always_loaded::over_budget(
            &loaded,
            policy.max_chars,
            self.working_dir,
            self.budget_base(),
        )?);
        findings.extend(crate::always_loaded::punctuation_findings(
            &loaded,
            self.working_dir,
        ));
        run.push("validate.always_loaded".into());
        Ok(())
    }
}
