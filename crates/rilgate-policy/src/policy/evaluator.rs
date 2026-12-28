use super::schema::{Action, Definition, PolicyDocument, Rule};
use crate::conditions::{Budget, Compiled, Request, Truth};
use crate::geoip::GeoDatabases;
use crate::host_load::{HOST_LOAD, HostLoad};
use crate::lookups::{LookupPlan, Lookups};
use crate::{AsnSets, IpSets, PolicySets};
use crate::{ChallengePolicy, PolicyAction, StepPolicy};
use anyhow::{Context, Result, ensure};
use http::{HeaderMap, Method};
use std::cell::Cell;
use std::collections::BTreeSet;
use std::sync::Arc;

#[derive(Debug, Clone)]
pub struct PolicyDecision {
  pub action: PolicyAction,
  pub weight: i32,
  pub steps: Arc<[StepPolicy]>,
  pub rule: Arc<str>,
  pub unresolved: bool,
  /// A DNS condition had no result in the lookups, so evaluating again with the
  /// results can change the decision.
  pub needs_lookups: bool,
}
#[derive(Debug)]
struct CompiledRule {
  rule: Rule,
  name: Arc<str>,
  condition: Compiled,
  steps: Arc<[StepPolicy]>,
}
#[derive(Debug)]
pub struct PolicyEngine {
  rules: Vec<CompiledRule>,
  counters: Vec<crate::counters::CompiledCounter>,
  default_action: PolicyAction,
  default_rule: Arc<str>,
  default_steps: Arc<[StepPolicy]>,
  empty_steps: Arc<[StepPolicy]>,
  challenge_steps: Arc<[StepPolicy]>,
  sets: PolicySets,
  geoip: GeoDatabases,
  lookup_plan: LookupPlan,
  host_load: &'static HostLoad,
}

impl Definition {
  pub fn resolved_rules(&self) -> Result<(Vec<Rule>, Action)> {
    let default = self.default_action.unwrap_or(Action::Allow);
    ensure!(
      default != Action::Score,
      "policy.default_action: score is not terminal"
    );
    let mut rules = self.rules.clone().unwrap_or_default();
    if let Some(score) = &self.score {
      http::HeaderName::from_bytes(score.debug_header.name.as_bytes())
        .context("policy.score.debug_header.name: expected an HTTP header name")?;
      for threshold in score
        .thresholds
        .iter()
        .take(score.thresholds.len().saturating_sub(1))
      {
        ensure!(
          threshold.min.is_some(),
          "policy.score.thresholds: only the last threshold can omit min"
        );
      }
      for pair in score.thresholds.windows(2) {
        ensure!(
          pair[0].min > pair[1].min,
          "policy.score.thresholds: min values must be unique and strictly descending"
        );
      }
      for threshold in &score.thresholds {
        ensure!(
          threshold.action != Action::Score,
          "policy.score.thresholds: score is not terminal"
        );
        rules.push(Rule {
          name: threshold
            .min
            .map_or_else(|| "score fallback".into(), |min| format!("score >= {min}")),
          when: super::schema::Condition {
            score: Some(super::schema::NumberMatch {
              // The lowest score makes the fallback match the complete score range.
              gte: Some(threshold.min.unwrap_or(i32::MIN)),
              ..Default::default()
            }),
            ..Default::default()
          },
          action: threshold.action,
          score: None,
          challenge: threshold.challenge.clone(),
        });
      }
    }
    Ok((rules, default))
  }
}
impl PolicyDocument {
  pub fn challenges(&self) -> Result<Vec<(String, StepPolicy)>> {
    Ok(
      self
        .challenge_policies()?
        .into_iter()
        .flat_map(|(name, policy)| {
          let steps = policy.step_policies();
          let multiple = steps.len() > 1;
          steps
            .into_iter()
            .enumerate()
            .filter(|(_, step)| step.hook.is_none())
            .map(move |(i, step)| {
              (
                if multiple {
                  format!("{name} step {}", i + 1)
                } else {
                  name.clone()
                },
                step,
              )
            })
        })
        .collect(),
    )
  }
  pub fn challenge_policies(&self) -> Result<Vec<(String, ChallengePolicy)>> {
    let (rules, default) = self.policy.resolved_rules()?;
    let mut choices: Vec<_> = rules
      .into_iter()
      .filter(|r| r.action == Action::Challenge)
      .map(|r| (r.name, r.challenge.unwrap_or_default()))
      .collect();
    let remote: BTreeSet<&str> = self
      .signals
      .ip_sets
      .iter()
      .filter(|(_, definition)| definition.url.is_some())
      .map(|(name, _)| name.as_str())
      .collect();
    if !remote.is_empty() {
      for rule in self.policy.rules.iter().flatten() {
        if rule.action == Action::Deny && rule.when.references(&remote) {
          choices.push((
            format!("{} (unknown ip set)", rule.name),
            ChallengePolicy::default(),
          ));
        }
      }
    }
    if self.signals.geoip.is_some() {
      for rule in self.policy.rules.iter().flatten() {
        if rule.action == Action::Deny && rule.when.uses_geoip() {
          choices.push((
            format!("{} (unknown geoip)", rule.name),
            ChallengePolicy::default(),
          ));
        }
      }
    }
    for rule in self.policy.rules.iter().flatten() {
      if rule.action == Action::Deny && rule.when.uses_dns() {
        choices.push((
          format!("{} (unknown dns)", rule.name),
          ChallengePolicy::default(),
        ));
      }
    }
    if default == Action::Challenge {
      choices.push(("policy.default_action".into(), ChallengePolicy::default()));
    }
    Ok(choices)
  }
}
impl PolicyEngine {
  pub fn from_definition(document: &PolicyDocument) -> Result<Self> {
    Self::from_definition_with(document, None)
  }

  /// Compiles the definition. Remote feed sets and GeoIP databases whose source
  /// matches one of `previous` keep the data that engine has loaded.
  pub fn from_definition_with(
    document: &PolicyDocument,
    previous: Option<&PolicyEngine>,
  ) -> Result<Self> {
    let definition = &document.policy;
    let signals = &document.signals;
    let (source, default) = definition.resolved_rules()?;
    let sets = PolicySets {
      ip: IpSets::compile_with(&signals.ip_sets, previous.map(|e| &e.sets().ip))?,
      asn: AsnSets::compile_with(
        "signals.asn_sets",
        &signals.asn_sets,
        previous.map(|e| &e.sets().asn),
      )?,
    };
    let geoip =
      GeoDatabases::compile_with(signals.geoip.as_ref(), previous.map(PolicyEngine::geoip))?;
    if let Some(dns) = &signals.dns {
      dns.validate()?;
    }
    if let Some(honeypot) = &signals.honeypot {
      honeypot.validate()?;
    }
    signals.feeds.validate()?;
    signals.host_load.validate()?;
    ensure!(
      source.len() <= 128,
      "policy: at most 128 rules and thresholds are supported"
    );
    let mut names = std::collections::HashSet::new();
    let mut budget = Budget::for_policy(
      signals.honeypot.is_some(),
      signals
        .counters
        .iter()
        .flat_map(|c| c.keys().cloned())
        .collect(),
    );
    let mut rules = Vec::new();
    let empty_steps: Arc<[StepPolicy]> = Arc::from([]);
    let challenge_steps: Arc<[StepPolicy]> = Arc::from([StepPolicy::default()]);
    for (index, rule) in source.into_iter().enumerate() {
      let explicit = definition.rules.as_ref().map_or(0, Vec::len);
      let path = if index < explicit {
        format!("policy.rules[{index}]")
      } else {
        format!("policy.score.thresholds[{}]", index - explicit)
      };
      ensure!(
        !rule.name.is_empty() && rule.name.len() <= 128 && names.insert(rule.name.clone()),
        "{path}: name must be unique and contain 1 to 128 bytes"
      );
      ensure!(
        rule.score.is_some() == (rule.action == Action::Score),
        "{path}.score: required only for action: score"
      );
      ensure!(
        rule.challenge.is_none() || rule.action == Action::Challenge,
        "{path}.challenge: only valid for action: challenge"
      );
      if let Some(challenge) = &rule.challenge {
        if let Some(steps) = &challenge.steps {
          for (i, step) in steps.iter().enumerate() {
            ensure!(
              step.hook.is_none() || (step.algorithm.is_none() && step.difficulty.is_none()),
              "{path}.challenge.steps[{i}]: use either hook or algorithm and difficulty"
            );
          }
        }
        ensure!(
          (challenge.steps.is_none()
            || (challenge.hook.is_none()
              && challenge.algorithm.is_none()
              && challenge.difficulty.is_none()))
            && (challenge.hook.is_none()
              || (challenge.algorithm.is_none() && challenge.difficulty.is_none())),
          "{path}.challenge: use exactly one of steps, hook, or algorithm and difficulty"
        );
        ensure!(
          challenge
            .steps
            .as_ref()
            .is_none_or(|steps| (1..=rilgate_protocol::MAX_CHALLENGE_STEPS).contains(&steps.len())),
          "{path}.challenge.steps: expected 1 to 4 steps"
        );
      }
      let condition = Compiled::compile(
        &rule.when,
        &format!("{path}.when"),
        0,
        &mut budget,
        &sets,
        &geoip,
      )?;
      let steps = if rule.action == Action::Challenge {
        Arc::from(rule.challenge.as_ref().map_or_else(
          || vec![StepPolicy::default()],
          ChallengePolicy::step_policies,
        ))
      } else {
        empty_steps.clone()
      };
      rules.push(CompiledRule {
        steps,
        name: rule.name.as_str().into(),
        rule,
        condition,
      });
    }
    let counters = crate::counters::compile(document, &sets, &geoip, &mut budget)?;
    let lookup_plan = LookupPlan {
      dnsbl_zones: budget.dnsbl_zones.into_iter().collect(),
      reverse_dns: budget.reverse_dns,
    };
    Ok(Self {
      rules,
      counters,
      default_rule: match default {
        PolicyAction::Allow => "default-allow",
        PolicyAction::Deny => "default-deny",
        _ => "default-challenge",
      }
      .into(),
      default_action: default,
      challenge_steps: challenge_steps.clone(),
      default_steps: if default == Action::Challenge {
        challenge_steps
      } else {
        empty_steps.clone()
      },
      empty_steps,
      sets,
      geoip,
      lookup_plan,
      host_load: &HOST_LOAD,
    })
  }
  /// Reads host load samples from `load` in place of the process-wide sampler.
  pub fn with_host_load(mut self, load: &'static HostLoad) -> Self {
    self.host_load = load;
    self
  }
  /// Reports whether rules or counter selection compare the host load.
  pub fn uses_load(&self) -> bool {
    self.rules.iter().any(|entry| entry.rule.when.uses_load())
      || self.counters.iter().any(|counter| {
        counter
          .definition
          .count_when
          .as_ref()
          .is_some_and(|c| c.uses_load())
      })
  }
  pub fn counters(&self) -> &[crate::counters::CompiledCounter] {
    &self.counters
  }
  pub fn counter_values(
    &self,
    request: &Request<'_>,
    mut read: impl FnMut(usize, crate::counters::CounterKey, bool) -> Option<u32>,
  ) -> Vec<Option<u32>> {
    self
      .counters
      .iter()
      .enumerate()
      .map(|(index, counter)| {
        if !counter.used {
          return None;
        }
        counter
          .key(request, &self.geoip)
          .and_then(|key| read(index, key, counter.selects(request, self.host_load)))
      })
      .collect()
  }
  pub fn sets(&self) -> &PolicySets {
    &self.sets
  }
  pub fn geoip(&self) -> &GeoDatabases {
    &self.geoip
  }
  /// The lookups that the conditions of this policy can use.
  pub fn lookup_plan(&self) -> &LookupPlan {
    &self.lookup_plan
  }
  pub fn evaluate(&self, headers: &HeaderMap, path: &str, initial_weight: i32) -> PolicyDecision {
    let host = headers
      .get(http::header::HOST)
      .and_then(|value| value.to_str().ok())
      .unwrap_or_default()
      .to_ascii_lowercase();
    self.evaluate_context(
      &Request {
        trusted_peer: false,
        headers,
        host: &host,
        path,
        method: &Method::GET,
        client_ip: None,
        query: &crate::conditions::Query::default(),
        lookups: &Lookups::NONE,
      },
      initial_weight,
    )
  }
  pub fn evaluate_context(&self, request: &Request<'_>, mut weight: i32) -> PolicyDecision {
    // A decision is unresolved when any rule evaluated on the way to it,
    // including the deciding rule, depended on unavailable IP set data.
    let mut unresolved = false;
    let needs_lookups = Cell::new(false);
    for entry in &self.rules {
      let truth = entry
        .condition
        .matches(request, weight, self.host_load, &needs_lookups);
      unresolved |= truth == Truth::Unknown;
      match (entry.rule.action, truth) {
        (_, Truth::False) => {}
        (Action::Allow, Truth::True) => {
          return self.decision(
            entry,
            PolicyAction::Allow,
            weight,
            unresolved,
            needs_lookups.get(),
          );
        }
        (Action::Allow, Truth::Unknown) => {}
        (Action::Deny, Truth::True) => {
          return self.decision(
            entry,
            PolicyAction::Deny,
            weight,
            unresolved,
            needs_lookups.get(),
          );
        }
        (Action::Deny, Truth::Unknown) => {
          // Unavailable data degrades a deny rule to a challenge, bounding the
          // impact of a feed outage on a denylist.
          return PolicyDecision {
            action: PolicyAction::Challenge,
            weight,
            steps: self.challenge_steps.clone(),
            rule: entry.name.clone(),
            unresolved,
            needs_lookups: needs_lookups.get(),
          };
        }
        (Action::Challenge, _) => {
          return self.decision(
            entry,
            PolicyAction::Challenge,
            weight,
            unresolved,
            needs_lookups.get(),
          );
        }
        (Action::Score, _) => {
          let score = entry.rule.score.unwrap_or(0);
          if truth == Truth::True || score > 0 {
            weight = weight.saturating_add(score);
          }
        }
      }
    }
    PolicyDecision {
      action: self.default_action,
      weight,
      steps: self.default_steps.clone(),
      rule: self.default_rule.clone(),
      unresolved,
      needs_lookups: needs_lookups.get(),
    }
  }

  fn decision(
    &self,
    entry: &CompiledRule,
    action: PolicyAction,
    weight: i32,
    unresolved: bool,
    needs_lookups: bool,
  ) -> PolicyDecision {
    PolicyDecision {
      action,
      weight,
      steps: if action == PolicyAction::Challenge {
        entry.steps.clone()
      } else {
        self.empty_steps.clone()
      },
      rule: entry.name.clone(),
      unresolved,
      needs_lookups,
    }
  }
}
