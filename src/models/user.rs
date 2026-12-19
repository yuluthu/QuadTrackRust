use std::collections::HashMap;

use laravel::auth::{Authenticatable, RememberToken, UserProvider};
use laravel::db;
use laravel::hash::PasswordHash;
use laravel::mail::Address;
use laravel::model::{Faker, IntoCreate, create, factory, model, update};
use laravel::time::Timestamp;
use serde::Serialize;

#[model]
#[derive(Authenticatable)]
pub struct User {
    pub id: i64,
    pub name: String,
    // Admins may add players who have no email address, and so can't sign in...
    pub email: Option<String>,
    pub email_verified_at: Option<Timestamp>,
    #[serde(skip)]
    pub password: PasswordHash,
    #[serde(skip)]
    pub remember_token: Option<RememberToken>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    // Set when the user is deleted, which hides them...
    #[serde(skip)]
    pub deleted_at: Option<Timestamp>,
}

impl User {
    /// The user, unless they've been deleted.
    pub async fn find_active(id: i64) -> laravel::Result<Option<Self>> {
        Self::query()
            .filter(Self::id.eq(id) & Self::deleted_at.is_null())
            .first()
            .await
    }

    /// Everyone's id and name, by name.
    pub async fn names() -> laravel::Result<Vec<(i64, String)>> {
        db::query!("SELECT id, name FROM users WHERE deleted_at IS NULL ORDER BY name")
            .select_as()
            .await
    }

    /// The id and name of everyone who isn't in a club, by name.
    pub async fn names_without_club() -> laravel::Result<Vec<(i64, String)>> {
        db::query!(
            "SELECT id, name FROM users
            WHERE deleted_at IS NULL AND id NOT IN (SELECT user_id FROM club_user)
            ORDER BY name"
        )
        .select_as()
        .await
    }

    /// The id, name and club name of everyone, or just `id`, by name.
    pub async fn with_club_name(id: Option<i64>) -> laravel::Result<Vec<(i64, String, Option<String>)>> {
        db::query!(
            "SELECT users.id, users.name, clubs.name FROM users
            LEFT JOIN club_user ON club_user.user_id = users.id
            LEFT JOIN clubs ON clubs.id = club_user.club_id
            WHERE users.deleted_at IS NULL AND ({id} IS NULL OR users.id = {id})
            ORDER BY users.name"
        )
        .select_as()
        .await
    }

    /// The name and club logo of each of these users.
    pub async fn with_club_logo(ids: &[i64]) -> laravel::Result<HashMap<i64, (String, Option<String>)>> {
        if ids.is_empty() {
            return Ok(HashMap::new());
        }

        Ok(db::query!(
            "SELECT users.id, users.name, clubs.logo FROM users
            LEFT JOIN club_user ON club_user.user_id = users.id
            LEFT JOIN clubs ON clubs.id = club_user.club_id
            WHERE users.id IN ({...ids}) AND users.deleted_at IS NULL"
        )
        .select_as::<(i64, String, Option<String>)>()
        .await?
        .into_iter()
        .map(|(id, name, logo)| (id, (name, logo)))
        .collect())
    }

    /// Deleted users, latest first.
    pub async fn deleted() -> laravel::Result<Vec<DeletedUser>> {
        db::query!(
            "SELECT users.id, users.name, clubs.name AS club_name, users.deleted_at FROM users
            LEFT JOIN club_user ON club_user.user_id = users.id
            LEFT JOIN clubs ON clubs.id = club_user.club_id
            WHERE users.deleted_at IS NOT NULL
            ORDER BY users.deleted_at DESC, users.id DESC"
        )
        .select_as()
        .await
    }

    /// Whether the user holds `role` for exactly this scope: no club and no event means everywhere.
    pub async fn has_role(&self, role: i64, club: Option<i64>, event: Option<i64>) -> laravel::Result<bool> {
        let id = self.id;

        let found = db::query!(
            "SELECT 1 FROM user_roles
            WHERE user_id = {id} AND deleted_at IS NULL AND role_id = {role} AND club_id <=> {club} AND event_id <=> {event}
            LIMIT 1"
        )
        .select_one()
        .await?;

        Ok(found.is_some())
    }

    pub async fn is_admin(&self) -> laravel::Result<bool> {
        self.has_role(Role::SITE_ADMIN, None, None).await
    }

    /// Site admins and global event admins run every event; a per-event admin runs only `event`.
    pub async fn can_manage_events(&self, event: Option<i64>) -> laravel::Result<bool> {
        let (id, site_admin, event_admin) = (self.id, Role::SITE_ADMIN, Role::EVENT_ADMIN);

        let found = db::query!(
            "SELECT 1 FROM user_roles
            WHERE user_id = {id} AND deleted_at IS NULL AND club_id IS NULL
                AND ((role_id = {site_admin} AND event_id IS NULL)
                    OR (role_id = {event_admin} AND (event_id IS NULL OR event_id <=> {event})))
            LIMIT 1"
        )
        .select_one()
        .await?;

        Ok(found.is_some())
    }

    /// Site admins and the club's own admins.
    pub async fn can_manage_club(&self, club: i64) -> laravel::Result<bool> {
        let (id, site_admin, club_admin) = (self.id, Role::SITE_ADMIN, Role::CLUB_ADMIN);

        let found = db::query!(
            "SELECT 1 FROM user_roles
            WHERE user_id = {id} AND deleted_at IS NULL AND event_id IS NULL
                AND ((role_id = {site_admin} AND club_id IS NULL) OR (role_id = {club_admin} AND club_id = {club}))
            LIMIT 1"
        )
        .select_one()
        .await?;

        Ok(found.is_some())
    }
}

#[derive(Serialize, db::FromRow)]
pub struct DeletedUser {
    id: i64,
    name: String,
    club_name: Option<String>,
    deleted_at: Timestamp,
}

/// The session guard's users. Deleted ones aren't found, so they're signed out and can't log in or reset a password.
pub struct ActiveUsers;

impl UserProvider for ActiveUsers {
    type User = User;

    async fn find(&self, id: &i64) -> laravel::Result<Option<User>> {
        User::find_active(*id).await
    }

    async fn find_for_login(&self, email: &str) -> laravel::Result<Option<User>> {
        User::query()
            .filter(User::email.eq(email) & User::deleted_at.is_null())
            .first()
            .await
    }

    async fn update_password(&self, user: &User, password: &PasswordHash) -> laravel::Result<()> {
        let mut user = user.clone();
        update!(user {
            password: password.clone()
        })
        .await
    }

    async fn update_remember_token(&self, user: &User, token: &str) -> laravel::Result<()> {
        let id = user.id;
        db::query!("UPDATE users SET remember_token = {token} WHERE id = {id}")
            .update()
            .await?;

        Ok(())
    }
}

impl From<&User> for Address {
    fn from(user: &User) -> Self {
        // Players added without an email address can't ask for a reset link, so this stays unused for them...
        Address::new(user.email.as_deref().unwrap_or_default()).with_name(&user.name)
    }
}

#[factory(User)]
pub struct UserFactory;

impl UserFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<User> {
        create!(User {
            name: fake.name(),
            email: fake.unique().email(),
            email_verified_at: laravel::now(),
            password: "password",
        })
    }

    /// A role that covers everything (no club or event): a site admin unless another role is given.
    pub fn with_role(self, role: i64) -> Self {
        self.after_creating(move |user| async move {
            create!(UserRole {
                user_id: user.id,
                role_id: role
            })
            .await?;

            Ok(())
        })
    }

    pub fn unverified(self) -> Self {
        self.state(|user, _| user.email_verified_at(None::<Timestamp>))
    }
}

/// A role a user holds: everywhere when club_id and event_id are null, else for that club or event.
#[model]
pub struct UserRole {
    pub id: i64,
    pub user_id: i64,
    pub role_id: i64,
    pub club_id: Option<i64>,
    pub event_id: Option<i64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    // Set when the role is taken away, which hides the row...
    pub deleted_at: Option<Timestamp>,
}

impl UserRole {
    /// The roles of everyone who runs every event, site admins last.
    pub async fn global_event_roles() -> laravel::Result<Vec<Self>> {
        Self::query()
            .filter(
                Self::role_id.is_in([Role::SITE_ADMIN, Role::EVENT_ADMIN])
                    & Self::club_id.is_null()
                    & Self::event_id.is_null()
                    & Self::deleted_at.is_null(),
            )
            .order_by(Self::role_id.desc())
            .get()
            .await
    }

    /// The roles of everyone who runs particular events rather than all of them.
    pub async fn single_event_roles() -> laravel::Result<Vec<Self>> {
        Self::query()
            .filter(Self::role_id.eq(Role::EVENT_ADMIN) & Self::event_id.is_not_null() & Self::deleted_at.is_null())
            .get()
            .await
    }

    /// The id, name and team there of each admin of one event, by name.
    pub async fn event_admins(event: i64) -> laravel::Result<Vec<(i64, String, Option<String>)>> {
        let role = Role::EVENT_ADMIN;

        db::query!(
            "SELECT users.id, users.name, teams.name FROM user_roles
            JOIN users ON users.id = user_roles.user_id
            LEFT JOIN event_rosters ON event_rosters.user_id = user_roles.user_id AND event_rosters.event_id = {event}
                AND event_rosters.deleted_at IS NULL
            LEFT JOIN teams ON teams.id = event_rosters.team_id
            WHERE user_roles.role_id = {role} AND user_roles.event_id = {event} AND user_roles.deleted_at IS NULL
            ORDER BY users.name"
        )
        .select_as()
        .await
    }

    /// The users who are admins of the club, longest-standing first.
    pub async fn club_admin_ids(club: i64) -> laravel::Result<Vec<i64>> {
        Self::query()
            .filter(Self::role_id.eq(Role::CLUB_ADMIN) & Self::club_id.eq(club) & Self::deleted_at.is_null())
            .order_by(Self::id)
            .pluck(Self::user_id)
            .await
    }

    /// The names of each club's admins, by name.
    pub async fn club_admin_names() -> laravel::Result<HashMap<i64, Vec<String>>> {
        let role = Role::CLUB_ADMIN;
        let mut names: HashMap<i64, Vec<String>> = HashMap::new();

        for (club, name) in db::query!(
            "SELECT user_roles.club_id, users.name FROM user_roles
            JOIN users ON users.id = user_roles.user_id
            WHERE user_roles.role_id = {role} AND user_roles.club_id IS NOT NULL AND user_roles.deleted_at IS NULL
            ORDER BY users.name"
        )
        .select_as::<(i64, String)>()
        .await?
        {
            names.entry(club).or_default().push(name);
        }

        Ok(names)
    }

    /// The clubs the user is an admin of.
    pub async fn clubs_run_by(user: i64) -> laravel::Result<Vec<i64>> {
        let clubs = Self::query()
            .filter(Self::role_id.eq(Role::CLUB_ADMIN) & Self::user_id.eq(user) & Self::deleted_at.is_null())
            .pluck(Self::club_id)
            .await?;

        Ok(clubs.into_iter().flatten().collect())
    }

    /// Roles taken away from people who are still here, latest first.
    pub async fn deleted() -> laravel::Result<Vec<DeletedRole>> {
        db::query!(
            "SELECT user_roles.id, users.name, roles.name AS role, COALESCE(clubs.name, events.name) AS scope,
                user_roles.deleted_at
            FROM user_roles
            JOIN users ON users.id = user_roles.user_id
            JOIN roles ON roles.id = user_roles.role_id
            LEFT JOIN clubs ON clubs.id = user_roles.club_id
            LEFT JOIN events ON events.id = user_roles.event_id
            WHERE user_roles.deleted_at IS NOT NULL AND users.deleted_at IS NULL
            ORDER BY user_roles.deleted_at DESC, user_roles.id DESC"
        )
        .select_as()
        .await
    }
}

/// The scope is the club or event the role was for; null means everywhere.
#[derive(Serialize, db::FromRow)]
pub struct DeletedRole {
    id: i64,
    name: String,
    role: String,
    scope: Option<String>,
    deleted_at: Timestamp,
}

/// The rows of the roles table, which its migration inserts.
pub struct Role;

impl Role {
    pub const SITE_ADMIN: i64 = 1;
    pub const EVENT_ADMIN: i64 = 2;
    pub const CLUB_ADMIN: i64 = 3;
}

/// A referee test a user says they've passed.
#[model]
pub struct UserRefereeTest {
    pub id: i64,
    pub user_id: i64,
    pub referee_test_id: i64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl UserRefereeTest {
    /// The referee tests the user has passed.
    pub async fn of_user(user: i64) -> laravel::Result<Vec<i64>> {
        Self::query()
            .filter(Self::user_id.eq(user))
            .pluck(Self::referee_test_id)
            .await
    }

    /// The referee tests each user has passed, in test order.
    pub async fn by_user() -> laravel::Result<HashMap<i64, Vec<i64>>> {
        let mut tests: HashMap<i64, Vec<i64>> = HashMap::new();

        for passed in Self::query().order_by(Self::referee_test_id).get().await? {
            tests.entry(passed.user_id).or_default().push(passed.referee_test_id);
        }

        Ok(tests)
    }
}

/// The rows of the referee_tests table, which its migration inserts.
pub struct RefereeTest;

impl RefereeTest {
    pub const HEAD_REFEREE: i64 = 1;
    pub const ASSISTANT_REFEREE: i64 = 2;
    pub const FLAG_REFEREE: i64 = 3;

    /// Every test's id and name, in order.
    pub async fn names() -> laravel::Result<Vec<(i64, String)>> {
        db::query!("SELECT id, name FROM referee_tests ORDER BY id")
            .select_as()
            .await
    }
}
