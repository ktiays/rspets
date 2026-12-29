use super::{
    DbStore, PET_COLUMNS,
    data::draw_gacha_rarity,
    queries::{
        PetInteraction, apply_experience_gain, build_pet_from_template, ensure_interaction_allowed,
        get_pet_by_id_locked, get_species_template_locked, get_user_resource_locked,
        insert_pet_locked, list_pet_skills_locked, load_pet_for_action,
        next_generated_pet_name_locked, pet_from_row, remaining_cooldown_seconds,
        select_template_for_rarity_locked, sync_pet_skills_locked, update_pet_locked,
        upsert_user_resource_locked, user_exists_locked,
    },
};
use crate::http_server::models::{
    BattleStats, GachaError, GachaResponse, Pet, PetActionError, PetInteractionResponse,
    PetSkillDetail, PetSkillError, Rarity, SpeciesTemplate, UserResource,
};
use rand::Rng;
use rusqlite::params;

impl DbStore {
    pub async fn get_species_template(&self, template_id: &str) -> Option<SpeciesTemplate> {
        let conn = self.conn.lock().await;
        get_species_template_locked(&conn, template_id).unwrap_or_default()
    }

    pub async fn list_pet_skills(&self, pet_id: &str) -> Option<Vec<PetSkillDetail>> {
        let conn = self.conn.lock().await;
        let pet = get_pet_by_id_locked(&conn, pet_id).ok()??;
        sync_pet_skills_locked(&conn, &pet).ok()?;
        list_pet_skills_locked(&conn, pet_id).ok()
    }

    pub async fn set_equipped_skills(
        &self,
        pet_id: &str,
        skill_ids: &[String],
    ) -> Result<Vec<PetSkillDetail>, PetSkillError> {
        let conn = self.conn.lock().await;
        let pet = get_pet_by_id_locked(&conn, pet_id)
            .map_err(|_| PetSkillError::PetNotFound)?
            .ok_or(PetSkillError::PetNotFound)?;

        sync_pet_skills_locked(&conn, &pet).map_err(|_| PetSkillError::PetNotFound)?;
        let available_skills =
            list_pet_skills_locked(&conn, pet_id).map_err(|_| PetSkillError::PetNotFound)?;

        if skill_ids.is_empty() || skill_ids.len() > 4 {
            return Err(PetSkillError::InvalidLoadout);
        }

        for skill_id in skill_ids {
            if !available_skills
                .iter()
                .any(|skill| &skill.skill_id == skill_id)
            {
                return Err(PetSkillError::SkillNotLearned {
                    skill_id: skill_id.clone(),
                });
            }
        }

        conn.execute(
            "UPDATE pet_skills SET is_equipped = 0 WHERE pet_id = ?1",
            [pet_id],
        )
        .map_err(|_| PetSkillError::PetNotFound)?;
        for skill_id in skill_ids {
            conn.execute(
                "UPDATE pet_skills SET is_equipped = 1 WHERE pet_id = ?1 AND skill_id = ?2",
                params![pet_id, skill_id],
            )
            .map_err(|_| PetSkillError::PetNotFound)?;
        }

        list_pet_skills_locked(&conn, pet_id).map_err(|_| PetSkillError::PetNotFound)
    }

    #[cfg(test)]
    pub async fn create_pet_from_template(
        &self,
        name: String,
        template_id: &str,
        owner_id: &str,
    ) -> Option<Pet> {
        let conn = self.conn.lock().await;
        let mut rng = rand::rng();

        if !user_exists_locked(&conn, owner_id).ok()? {
            return None;
        }

        let template = get_species_template_locked(&conn, template_id).ok()??;
        let pet = build_pet_from_template(
            if name.trim().is_empty() {
                template.name.clone()
            } else {
                name
            },
            &template,
            Some(owner_id.to_string()),
            false,
            None,
            &mut rng,
        );

        insert_pet_locked(&conn, &pet).ok()?;
        sync_pet_skills_locked(&conn, &pet).ok()?;
        Some(pet)
    }

    pub async fn gacha_pet(&self, user_id: &str) -> Result<GachaResponse, GachaError> {
        let now = chrono::Utc::now();
        let now_rfc3339 = now.to_rfc3339();
        let conn = self.conn.lock().await;
        let mut rng = rand::rng();

        if !user_exists_locked(&conn, user_id).map_err(|_| GachaError::UserNotFound)? {
            return Err(GachaError::UserNotFound);
        }

        let owned_pet_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM pets WHERE owner_id = ?1",
                [user_id],
                |row| row.get(0),
            )
            .map_err(|_| GachaError::PetLimitReached { limit: 15 })?;
        if owned_pet_count >= 15 {
            return Err(GachaError::PetLimitReached { limit: 15 });
        }

        let mut resources = get_user_resource_locked(&conn, user_id)
            .map_err(|_| GachaError::UserNotFound)?
            .unwrap_or(UserResource {
                user_id: user_id.to_string(),
                pet_coins: 0,
                gacha_pity_counter: 0,
                last_daily_bonus: None,
                starter_gacha_claimed: false,
                last_gacha_at: None,
            });

        if let Some(remaining_seconds) =
            remaining_cooldown_seconds(resources.last_gacha_at.as_deref(), 10)
        {
            return Err(GachaError::CooldownActive { remaining_seconds });
        }

        let is_free_roll = !resources.starter_gacha_claimed;
        if !is_free_roll && resources.pet_coins < 50 {
            return Err(GachaError::NotEnoughCoins {
                required: 50,
                current: resources.pet_coins,
            });
        }

        let rarity = draw_gacha_rarity(resources.gacha_pity_counter, &mut rng);
        let template = select_template_for_rarity_locked(&conn, rarity, &mut rng)?
            .ok_or(GachaError::NoTemplatesForRarity(rarity))?;

        if !is_free_roll {
            resources.pet_coins -= 50;
        }
        resources.starter_gacha_claimed = true;
        resources.last_gacha_at = Some(now_rfc3339.clone());

        let duplicate_count: i64 = conn
            .query_row(
                "
                SELECT COUNT(*)
                FROM pets
                WHERE owner_id = ?1 AND species_template_id = ?2
                ",
                params![user_id, &template.id],
                |row| row.get(0),
            )
            .map_err(|_| GachaError::UserNotFound)?;

        let mut refunded_coins = 0;
        let pet = if duplicate_count > 0 {
            refunded_coins = 10;
            resources.pet_coins += refunded_coins;
            None
        } else {
            let next_name = next_generated_pet_name_locked(&conn, user_id, &template)
                .map_err(|_| GachaError::UserNotFound)?;
            let pet = build_pet_from_template(
                next_name,
                &template,
                Some(user_id.to_string()),
                false,
                Some(now_rfc3339.clone()),
                &mut rng,
            );
            insert_pet_locked(&conn, &pet).map_err(|_| GachaError::UserNotFound)?;
            sync_pet_skills_locked(&conn, &pet).map_err(|_| GachaError::UserNotFound)?;
            Some(pet)
        };

        resources.gacha_pity_counter = if matches!(rarity, Rarity::Epic | Rarity::Legendary) {
            0
        } else {
            resources.gacha_pity_counter + 1
        };
        upsert_user_resource_locked(&conn, &resources).map_err(|_| GachaError::UserNotFound)?;

        let message = if refunded_coins > 0 {
            format!(
                "Rolled {}. You already own this species, so the duplicate was converted into {} Pet Coins.",
                template.name, refunded_coins
            )
        } else if is_free_roll {
            format!("Starter gacha granted {}.", template.name)
        } else {
            format!("Gacha granted {}.", template.name)
        };

        Ok(GachaResponse {
            pet,
            species_template_id: template.id,
            species_name: template.name,
            rarity: template.rarity,
            is_new_species: refunded_coins == 0,
            remaining_coins: resources.pet_coins,
            refunded_coins,
            message,
        })
    }

    pub async fn list_pets(&self, include_stray: bool) -> Vec<Pet> {
        let now = chrono::Utc::now();
        let conn = self.conn.lock().await;
        let sql = if include_stray {
            format!("SELECT {} FROM pets ORDER BY adopted_at", PET_COLUMNS)
        } else {
            format!(
                "SELECT {} FROM pets WHERE is_stray = 0 ORDER BY adopted_at",
                PET_COLUMNS
            )
        };

        let mut stmt = conn.prepare(&sql).expect("failed to prepare pet query");
        let rows = stmt
            .query_map([], pet_from_row)
            .expect("failed to list pets");

        rows.filter_map(|row| row.ok())
            .map(|pet| pet.with_decay().with_daily_reset(now))
            .collect()
    }

    pub async fn get_pet(&self, id: &str) -> Option<Pet> {
        let now = chrono::Utc::now();
        let conn = self.conn.lock().await;
        get_pet_by_id_locked(&conn, id)
            .unwrap_or_default()
            .map(|pet| pet.with_decay().with_daily_reset(now))
    }

    pub async fn delete_pet(&self, id: &str) -> bool {
        let conn = self.conn.lock().await;
        conn.execute("DELETE FROM pets WHERE id = ?1", [id])
            .unwrap_or_default()
            > 0
    }

    pub async fn adopt_pet(&self, pet_id: &str, user_id: &str) -> Option<Pet> {
        let conn = self.conn.lock().await;
        if !user_exists_locked(&conn, user_id).ok()? {
            return None;
        }

        let mut pet = get_pet_by_id_locked(&conn, pet_id).ok()??;
        if !pet.is_stray {
            return None;
        }

        pet.owner_id = Some(user_id.to_string());
        pet.is_stray = false;
        pet.adopted_at = chrono::Utc::now().to_rfc3339();
        pet.last_interacted_at = None;
        update_pet_locked(&conn, &pet).ok()?;
        Some(pet)
    }

    pub async fn transfer_pet(&self, pet_id: &str, target_user_id: &str) -> Option<Pet> {
        let conn = self.conn.lock().await;
        if !user_exists_locked(&conn, target_user_id).ok()? {
            return None;
        }

        let mut pet = get_pet_by_id_locked(&conn, pet_id).ok()??;
        if pet.is_stray || pet.owner_id.is_none() {
            return None;
        }

        pet.owner_id = Some(target_user_id.to_string());
        update_pet_locked(&conn, &pet).ok()?;
        Some(pet)
    }

    pub async fn rename_pet(&self, pet_id: &str, new_name: String) -> Option<Pet> {
        let conn = self.conn.lock().await;
        let mut pet = get_pet_by_id_locked(&conn, pet_id).ok()??;
        pet.name = new_name;
        update_pet_locked(&conn, &pet).ok()?;
        Some(pet)
    }

    pub async fn battle_stats_for_pet(&self, pet: &Pet) -> Option<BattleStats> {
        let template_id = pet.species_template_id.as_deref()?;
        let template = self.get_species_template(template_id).await?;
        Some(pet.calculate_stats(&template.base_stats()))
    }

    pub async fn species_trait_for_pet(&self, pet: &Pet) -> String {
        if let Some(template_id) = pet.species_template_id.as_deref()
            && let Some(template) = self.get_species_template(template_id).await
        {
            return template.description;
        }

        Self::species_trait(&pet.species).to_string()
    }

    pub fn species_trait(species: &str) -> &'static str {
        match species.to_ascii_lowercase().as_str() {
            "cat" => "Independent and tidy, but somewhat aloof.",
            "dog" => "Loyal and sturdy, with a strong bond to its trainer.",
            "bird" => "Quick and curious, always eager to scout ahead.",
            "fish" => "Calm and adaptable, with steady temperament.",
            "rabbit" => "Fast and energetic, but prone to restlessness.",
            "hamster" => "Small but lively, with surprising grit.",
            _ => "Balanced and approachable, without a specialized passive trait yet.",
        }
    }

    pub async fn feed_pet(&self, pet_id: &str) -> Result<PetInteractionResponse, PetActionError> {
        let conn = self.conn.lock().await;
        let now = chrono::Utc::now().to_rfc3339();
        let mut pet = load_pet_for_action(&conn, pet_id)?;
        ensure_interaction_allowed(&pet, PetInteraction::Feed)?;

        pet.hunger = (pet.hunger + 25).min(100);
        pet.health = (pet.health + 5).min(100);
        pet.energy = (pet.energy + 5).min(pet.max_energy());
        pet.touch();
        update_pet_locked(&conn, &pet).map_err(|_| PetActionError::NotFound)?;

        Ok(PetInteractionResponse {
            message: format!("You fed {}. They look satisfied.", pet.name),
            pet: Pet {
                last_interacted_at: Some(now),
                ..pet
            },
        })
    }

    pub async fn play_pet(&self, pet_id: &str) -> Result<PetInteractionResponse, PetActionError> {
        let conn = self.conn.lock().await;
        let now = chrono::Utc::now().to_rfc3339();
        let mut pet = load_pet_for_action(&conn, pet_id)?;
        ensure_interaction_allowed(&pet, PetInteraction::Play)?;

        apply_experience_gain(&mut pet, 10)?;
        pet.happiness = (pet.happiness + 20).min(100);
        pet.energy = (pet.energy - 15).max(0);
        pet.hunger = (pet.hunger - 10).max(0);
        pet.last_play_at = Some(now.clone());
        pet.touch();
        sync_pet_skills_locked(&conn, &pet).map_err(|_| PetActionError::NotFound)?;
        update_pet_locked(&conn, &pet).map_err(|_| PetActionError::NotFound)?;

        Ok(PetInteractionResponse {
            message: format!("You played with {}. They had a great time.", pet.name),
            pet: Pet {
                last_interacted_at: Some(now),
                ..pet
            },
        })
    }

    pub async fn sleep_pet(&self, pet_id: &str) -> Result<PetInteractionResponse, PetActionError> {
        let conn = self.conn.lock().await;
        let now = chrono::Utc::now().to_rfc3339();
        let mut pet = load_pet_for_action(&conn, pet_id)?;
        ensure_interaction_allowed(&pet, PetInteraction::Sleep)?;

        let energy_gain = 30 + pet.level * 2;
        pet.energy = (pet.energy + energy_gain).min(pet.max_energy());
        pet.health = (pet.health + 5).min(100);
        pet.hunger = (pet.hunger - 5).max(0);
        pet.touch();
        update_pet_locked(&conn, &pet).map_err(|_| PetActionError::NotFound)?;

        Ok(PetInteractionResponse {
            message: format!("{} took a solid rest and feels refreshed.", pet.name),
            pet: Pet {
                last_interacted_at: Some(now),
                ..pet
            },
        })
    }

    pub async fn groom_pet(&self, pet_id: &str) -> Result<PetInteractionResponse, PetActionError> {
        let conn = self.conn.lock().await;
        let now = chrono::Utc::now().to_rfc3339();
        let mut pet = load_pet_for_action(&conn, pet_id)?;
        ensure_interaction_allowed(&pet, PetInteraction::Groom)?;

        apply_experience_gain(&mut pet, 5)?;
        pet.cleanliness = 100;
        pet.happiness = (pet.happiness + 10).min(100);
        pet.health = (pet.health + 5).min(100);
        pet.last_groom_at = Some(now.clone());
        pet.touch();
        sync_pet_skills_locked(&conn, &pet).map_err(|_| PetActionError::NotFound)?;
        update_pet_locked(&conn, &pet).map_err(|_| PetActionError::NotFound)?;

        Ok(PetInteractionResponse {
            message: format!("You groomed {}. They are spotless now.", pet.name),
            pet: Pet {
                last_interacted_at: Some(now),
                ..pet
            },
        })
    }

    pub async fn train_pet(&self, pet_id: &str) -> Result<PetInteractionResponse, PetActionError> {
        let conn = self.conn.lock().await;
        let now = chrono::Utc::now().to_rfc3339();
        let mut pet = load_pet_for_action(&conn, pet_id)?;
        ensure_interaction_allowed(&pet, PetInteraction::Train)?;

        apply_experience_gain(&mut pet, 20)?;
        pet.energy = (pet.energy - 20).max(0);
        pet.hunger = (pet.hunger - 10).max(0);
        pet.happiness = (pet.happiness + 5).min(100);
        pet.last_train_at = Some(now.clone());
        pet.touch();
        sync_pet_skills_locked(&conn, &pet).map_err(|_| PetActionError::NotFound)?;
        update_pet_locked(&conn, &pet).map_err(|_| PetActionError::NotFound)?;

        Ok(PetInteractionResponse {
            message: format!("You trained {}. Their discipline improved.", pet.name),
            pet: Pet {
                last_interacted_at: Some(now),
                ..pet
            },
        })
    }

    pub async fn heal_pet(&self, pet_id: &str) -> Result<PetInteractionResponse, PetActionError> {
        let conn = self.conn.lock().await;
        let now = chrono::Utc::now().to_rfc3339();
        let mut pet = load_pet_for_action(&conn, pet_id)?;
        ensure_interaction_allowed(&pet, PetInteraction::Heal)?;

        pet.health = (pet.health + 30).min(100);
        pet.energy = (pet.energy - 10).max(0);
        pet.hunger = (pet.hunger - 5).max(0);
        pet.touch();
        update_pet_locked(&conn, &pet).map_err(|_| PetActionError::NotFound)?;

        Ok(PetInteractionResponse {
            message: format!("You treated {}. Their condition improved.", pet.name),
            pet: Pet {
                last_interacted_at: Some(now),
                ..pet
            },
        })
    }

    pub async fn explore_pet(
        &self,
        pet_id: &str,
    ) -> Result<PetInteractionResponse, PetActionError> {
        let conn = self.conn.lock().await;
        let now = chrono::Utc::now().to_rfc3339();
        let mut rng = rand::rng();
        let mut pet = load_pet_for_action(&conn, pet_id)?;
        ensure_interaction_allowed(&pet, PetInteraction::Explore)?;

        let xp_gain = rng.random_range(15..=25);
        apply_experience_gain(&mut pet, xp_gain)?;
        pet.energy = (pet.energy - 25).max(0);
        pet.hunger = (pet.hunger - 10).max(0);
        pet.cleanliness = (pet.cleanliness - 10).max(0);

        let event_roll = rng.random_range(0..100);
        let message = if event_roll < 15 {
            pet.happiness = (pet.happiness + 15).min(100);
            format!("{} explored a hidden trail and returned excited.", pet.name)
        } else if event_roll < 30 {
            pet.health = (pet.health - 10).max(0);
            format!(
                "{} pushed through rough terrain and came back with a few scrapes.",
                pet.name
            )
        } else {
            format!("{} explored the area and learned from the trip.", pet.name)
        };

        pet.last_explore_at = Some(now.clone());
        pet.touch();
        sync_pet_skills_locked(&conn, &pet).map_err(|_| PetActionError::NotFound)?;
        update_pet_locked(&conn, &pet).map_err(|_| PetActionError::NotFound)?;

        Ok(PetInteractionResponse {
            message,
            pet: Pet {
                last_interacted_at: Some(now),
                ..pet
            },
        })
    }
}
