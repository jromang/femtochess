//! The models of a family of machines, each by the MAME sets whose programs it runs: the one place
//! where a family's sets are written. [`crate::machines`] collects the families.

/// What a family's models have in common.
pub trait Catalogued: Copy + 'static {
    /// The MAME sets of the family's machines.
    const SETS: &'static [&'static str];

    /// The model that runs the program of MAME's set `set`; `None` if it is not of this family.
    fn of_set(set: &str) -> Option<Self>;
}

/// Declares a family's models with their MAME sets (the names of the archives on the card):
///
/// ```ignore
/// models! {
///     /// The machines of this family.
///     pub enum Model {
///         Leonardo = "leonardo",
///         /// The same hardware for both programs.
///         Clone = "one" | "other",
///     }
/// }
/// ```
///
/// A public family in which each model has one set also gets `ALL`, `set` and `of_set` as its own,
/// for those who go through its models (the tests, the examples).
macro_rules! models {
    (
        $(#[$meta:meta])*
        pub enum $Model:ident { $($(#[$doc:meta])* $model:ident = $set:literal),+ $(,)? }
    ) => {
        models! { @common [$(#[$meta])*] [pub] $Model { $($(#[$doc])* $model = $set),+ } }

        impl $Model {
            pub const ALL: [$Model; [$($set),+].len()] = [$($Model::$model),+];

            /// The model's MAME set, the name of its archive on the card.
            pub fn set(self) -> &'static str {
                match self {
                    $($Model::$model => $set),+
                }
            }

            /// The model of a MAME set.
            pub fn of_set(set: &str) -> Option<$Model> {
                <$Model as $crate::models::Catalogued>::of_set(set)
            }
        }
    };
    (
        $(#[$meta:meta])*
        $vis:vis enum $Model:ident { $($(#[$doc:meta])* $model:ident = $($set:literal)|+),+ $(,)? }
    ) => {
        models! { @common [$(#[$meta])*] [$vis] $Model { $($(#[$doc])* $model = $($set)|+),+ } }
    };
    (
        @common [$(#[$meta:meta])*] [$vis:vis]
        $Model:ident { $($(#[$doc:meta])* $model:ident = $($set:literal)|+),+ }
    ) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        $vis enum $Model {
            $($(#[$doc])* $model),+
        }

        impl $crate::models::Catalogued for $Model {
            const SETS: &'static [&'static str] = &[$($($set),+),+];

            fn of_set(set: &str) -> Option<$Model> {
                match set {
                    $($($set)|+ => Some($Model::$model),)+
                    _ => None,
                }
            }
        }
    };
}

/// A machine's `Debug`: how long it has run, not its memories.
macro_rules! debug_by_time {
    ($Machine:ident) => {
        impl std::fmt::Debug for $Machine {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.debug_struct(stringify!($Machine))
                    .field("seconds", &$crate::follow::Clocked::seconds(self))
                    .finish_non_exhaustive()
            }
        }
    };
}
