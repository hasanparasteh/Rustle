use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Viewer,
    Editor,
    SeoManager,
    Admin,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Permission {
    Read,
    Write,
    Metadata,
    SearchSettings,
    Configure,
}

pub const ROLES: [Role; 4] = [Role::Viewer, Role::Editor, Role::SeoManager, Role::Admin];

impl Role {
    pub fn allows(self, permission: Permission) -> bool {
        use Permission::*;
        match self {
            Self::Viewer => permission == Read,
            Self::Editor => matches!(permission, Read | Write | Metadata),
            Self::SeoManager => matches!(permission, Read | Metadata | SearchSettings),
            Self::Admin => true,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Viewer => "Viewer",
            Self::Editor => "Editor",
            Self::SeoManager => "SEO Manager",
            Self::Admin => "Admin",
        }
    }

    /// When a provider supplies overlapping groups, select one explicit role.
    /// No union of unrelated permissions is granted.
    #[cfg(feature = "sso")]
    pub fn precedence(&self) -> u8 {
        match self {
            Self::Viewer => 0,
            Self::SeoManager => 1,
            Self::Editor => 2,
            Self::Admin => 3,
        }
    }
}

#[test]
fn editor_and_search_permissions_are_independent() {
    use Permission::*;
    assert!(Role::SeoManager.allows(Metadata));
    assert!(Role::SeoManager.allows(SearchSettings));
    assert!(!Role::SeoManager.allows(Write));
    assert!(Role::Editor.allows(Write));
    assert!(!Role::Editor.allows(SearchSettings));
    assert!(!Role::Viewer.allows(Metadata));
    for role in ROLES {
        assert_eq!(role.allows(Configure), role == Role::Admin);
    }
}
