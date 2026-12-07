//! Data-access repositories ported from `api/db/repositories/*.ts`. Each mirrors
//! the corresponding drizzle repository the Node backend uses, operating on an
//! already-open rusqlite `Connection`.

pub mod media;
pub mod media_types;
pub mod meta;
pub mod page_settings;
pub mod settings;
pub mod pinned_metas;
pub mod meta_in_media_types;
pub mod meta_settings;
pub mod tabs;
pub mod video_metadata;
pub mod image_metadata;
pub mod related_media;
pub mod related_tags;
pub mod media_in_playlists;
pub mod values_in_media;
pub mod values_in_tags;
pub mod tags;
pub(crate) mod sqlval;
pub mod tags_in_tags;
pub mod tags_in_media;
pub mod tags_in_filter_rows;
pub mod filter_rows;
pub mod filter_rows_in_saved_filters;
pub mod saved_filters;
pub mod scene_identifications;
pub mod playlists;
pub mod media_types_in_watched_folders;
pub mod marks;
pub mod faces;
pub mod face_enrollments;
pub mod library_reset;
pub mod watched_folders;
pub mod folder_paths;
pub mod tags_in_folders;
pub mod home;
pub mod entity_trash;
pub mod tag_category_tree;
pub mod measurement;
pub mod meta_category_merge;
pub mod meta_category_duplicate;
pub mod bulk_meta_edit;
pub mod tag_merge;
pub mod tag_move_to_category;
pub mod chip_recipe;
