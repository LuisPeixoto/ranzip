//! Applying the steps of a plan that are about pieces of work.

use ranzip_core::AgentSlug;
use ranzip_core::plan::{Operation, Plan};

use super::{Executor, Outcome, answered_by, mark, said};

impl Executor {
    pub(super) async fn design_work(&self, plan: &Plan, index: usize, operation: &Operation) -> Outcome {
        let platform = &self.platform;
        let hub = &platform.hub;
        let step = plan.steps.get(index).ok_or("The plan has no such step.")?;
        let by = answered_by(plan, step);
        let note = mark(plan, index);
        let made = |name: &dyn std::fmt::Display| Ok(Some(name.to_string()));
        match operation {
            Operation::DesignWork {
                brief,
                title,
                goal,
                criteria,
                kind,
                repository,
                new_repository,
                sources,
                project,
                envelope,
                structure,
                allowance,
            } => {
                if let Some(allowance) = allowance {
                    platform.work.save_allowance_if_none(allowance).await.map_err(said)?;
                }
                // The agents of the design (the writers and the architects its size calls for), and the ready-made agents the build
                // names, are installed now when the person does not have them, and said on the card. An archived one is refused:
                // bringing it back is the person's choice.
                let architects = ranzip_core::architects_for(&brief.cleaned());
                let design = ranzip_core::design::design_agents(&architects);
                for agent in design.into_iter().chain(envelope.agents.iter().cloned()) {
                    let slug = AgentSlug::new(&agent).map_err(said)?;
                    match self.agent_card(&slug).await.map_err(said)? {
                        Some(false) => {}
                        Some(true) => {
                            return Err(format!(
                                "the agent {agent} is archived: bring it back in Agents, then approve again."
                            ));
                        }
                        None if ranzip_agents::starters::get(&agent).is_some() => {
                            hub.add_template_new(&agent, None, &note).await.map_err(said)?;
                        }
                        None => return Err(format!("there is no agent called {agent}.")),
                    }
                }
                let sources = self.attachments(&plan.conversation, sources).await?;
                let work = Box::pin(platform.work.create(ranzip_work::CreateWork {
                    title: title.clone(),
                    goal: goal.clone(),
                    criteria: criteria.clone(),
                    kind: *kind,
                    conversation: Some(plan.conversation.clone()),
                    plan: Some(plan.id),
                    envelope: envelope.clone(),
                    approved_by: by,
                    repository: repository.as_ref().map(std::path::PathBuf::from),
                    structure: structure.clone(),
                    design: Some(ranzip_work::DesignStart {
                        brief: brief.cleaned(),
                        sources,
                        new_repository: *new_repository,
                        project: project.clone(),
                    }),
                }))
                .await
                .map_err(said)?;
                Box::pin(platform.work.start_round(work.id)).await.map_err(said)?;
                made(&work.id)
            }
            _ => Err("That step is not a new system.".to_string()),
        }
    }

    pub(super) async fn perform_on_work(&self, plan: &Plan, index: usize, operation: &Operation) -> Outcome {
        let platform = &self.platform;
        let step = plan.steps.get(index).ok_or("The plan has no such step.")?;
        let by = answered_by(plan, step);
        let made = |name: &dyn std::fmt::Display| Ok(Some(name.to_string()));
        match operation {
            Operation::StartWork {
                title, goal, criteria, kind, repository, envelope, structure, allowance, ..
            } => {
                // The approval of the plan covered the ceiling it carried: it is saved now, before the work is held to it.
                if let Some(allowance) = allowance {
                    platform.work.save_allowance_if_none(allowance).await.map_err(said)?;
                }
                let work = Box::pin(platform.work.create(ranzip_work::CreateWork {
                    title: title.clone(),
                    goal: goal.clone(),
                    criteria: criteria.clone(),
                    kind: *kind,
                    conversation: Some(plan.conversation.clone()),
                    plan: Some(plan.id),
                    envelope: envelope.clone(),
                    approved_by: by,
                    repository: repository.as_ref().map(std::path::PathBuf::from),
                    structure: structure.clone(),
                    design: None,
                }))
                .await
                .map_err(said)?;
                Box::pin(platform.work.start_round(work.id)).await.map_err(said)?;
                made(&work.id)
            }
            Operation::ContinueWork { work } => {
                platform.work.resume(*work).await.map_err(said)?;
                made(work)
            }
            Operation::ExtendWork { work, envelope } => {
                platform.work.extend(*work, envelope.clone(), &by).await.map_err(said)?;
                made(work)
            }
            Operation::StopWork { work } => {
                platform.work.stop(*work).await.map_err(said)?;
                made(work)
            }
            Operation::ReplanWork { work, request } => {
                platform.work.replan(*work, request, &by, false).await.map_err(said)?;
                made(work)
            }
            Operation::ReviseWork { work, request, envelope, plan: only_plan } => {
                // The envelope is checked before anything changes, so a refused one does not leave a request recorded without it.
                if let Some(envelope) = envelope {
                    platform.work.check_build(envelope).map_err(said)?;
                }
                if *only_plan {
                    platform.work.revise_plan(*work, request, &by).await.map_err(said)?;
                } else {
                    platform.work.revise(*work, request, &by).await.map_err(said)?;
                }
                if let Some(envelope) = envelope {
                    platform.work.revise_build(*work, envelope, &by).await.map_err(said)?;
                }
                made(work)
            }
            _ => Err("That step is not about a piece of work.".to_string()),
        }
    }
}
