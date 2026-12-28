//! Stable failure codes for the response contract.
//! Each code is `ake.domain.reason`, listed once, with the class that fixes its exit code.
//! Exact constructor messages resolve here. A message built at run time resolves
//! in `dynamic`. Anything else uses the stage fallback, and `detail.text` keeps the text.

use crate::error::Code;

pub struct Registered {
    pub code: &'static str,
    pub exit: i32,
    /// The sentence this code stands for. The generated table is the reader.
    #[allow(dead_code)]
    pub meaning: &'static str,
}

#[allow(clippy::cognitive_complexity)]
pub fn code_of(class: Code, stage: &str, message: &str) -> &'static str {
    match (class, stage, message) {
        (Code::AccessDenied, "broker", "The broker connection was denied.") => {
            "ake.broker.connection_denied"
        }
        (Code::InvalidInput, "cli", "--read-only requires recall, get, index or resume.") => {
            "ake.cli.read_only_command_required"
        }
        (Code::InvalidInput, "cli", "--read-only uses the installed configuration.") => {
            "ake.cli.read_only_config_override"
        }
        (Code::InvalidInput, "config", "--read-only needs the configuration beside ake.") => {
            "ake.config.installed_config_required"
        }
        (Code::InvalidInput, "cli", "Give --body or --body-file, not both.") => {
            "ake.cli.give_body_file_not_both"
        }
        (Code::InvalidInput, "remember", "A status is one line of at most 120 characters.") => {
            "ake.remember.status_too_long"
        }
        (
            Code::InvalidInput,
            "cli",
            "Give a page key and its status, in quotes when it has spaces.",
        ) => "ake.cli.status_operands",
        (Code::InvalidInput, "cli", "Give exactly one page key.") => {
            "ake.cli.give_exactly_one_page_key"
        }
        (Code::InvalidInput, "cli", "Say what the task or question is.") => {
            "ake.cli.say_what_task_question"
        }
        (Code::InvalidInput, "cli", "Give at least one page key.") => {
            "ake.cli.give_least_one_page_key"
        }
        (Code::InvalidInput, "cli", "Give at most one key prefix.") => {
            "ake.cli.give_most_one_key_prefix"
        }
        (
            Code::InvalidInput,
            "cli",
            "--no-aliases and --no-links take the place of --alias and --link.",
        ) => "ake.cli.no_aliases_no_links_take_place_alias_link",
        (Code::InvalidInput, "cli", "--link takes <relation>:<key>.") => {
            "ake.cli.link_takes_relation_key"
        }
        (
            Code::Unavailable,
            "broker",
            "The broker did not start. Run `ake broker diagnose`, and `ake store init` on a new machine.",
        ) => "ake.broker.start_failed",
        (Code::Conflict, "store", "The data root is not empty.") => "ake.store.data_root_not_empty",
        (Code::Conflict, "credential", "The credential file already exists.") => {
            "ake.credential.credential_file_already_exists"
        }
        (
            Code::Conflict,
            "store",
            "The data root holds a database that was never initialized. Remove the data root and run store init again.",
        ) => "ake.store.data_root_holds_database_never_initialized_remov",
        (Code::Conflict, "credential", "The recovered credential is not an owner credential.") => {
            "ake.credential.recovered_credential_not_owner_credential"
        }
        (Code::CorruptData, "credential", "Stored credential digest does not match the stage.") => {
            "ake.credential.stored_credential_digest_does_not_match_stage"
        }
        (Code::CorruptData, "credential", "Stored actions are invalid.") => {
            "ake.credential.stored_actions_rejected"
        }
        (Code::CorruptData, "credential", "Stored action is invalid.") => {
            "ake.credential.stored_action_rejected"
        }
        (Code::CorruptData, "credential", "Stored action is not in the contract.") => {
            "ake.credential.stored_action_not_contract"
        }
        (Code::CorruptData, "credential", "Credential scope is invalid.") => {
            "ake.credential.credential_scope_rejected"
        }
        (Code::InvalidInput, "request", "Operation is not recognized.") => {
            "ake.request.operation_not_recognized"
        }
        (Code::InvalidInput, "policy", "Grants must be an array.") => {
            "ake.policy.grants_must_array"
        }
        (
            Code::InvalidInput,
            "namespace",
            "--namespace-id does not match the payload namespace_id.",
        ) => "ake.namespace.namespace_does_not_match_payload_namespace_id",
        (
            Code::InvalidInput,
            "config",
            "No configuration: pass --config, set AKE_CONFIG_PATH, or install with tools/install.py.",
        ) => "ake.config.missing",
        (Code::InvalidInput, "input", "--payload-file path must be absolute or '-'.") => {
            "ake.input.input_path_must_absolute"
        }
        (Code::InvalidInput, "restore", "backup_path must be absolute.") => {
            "ake.restore.backup_path_must_absolute"
        }
        (
            Code::InvalidInput,
            "cli",
            "Command is not recognized. Agents use: ake recall <question>, ake get <key>, ake index <prefix>, ake remember <key>.",
        ) => "ake.cli.command_not_recognized",
        (Code::InvalidInput, "config", "Configuration path must be absolute.") => {
            "ake.config.configuration_path_must_absolute"
        }
        (Code::InvalidInput, "config", "Unsupported configuration schema.") => {
            "ake.config.unsupported_configuration_schema"
        }
        (
            Code::InvalidInput,
            "config",
            "Endpoint must be a local named pipe or an absolute unix socket.",
        ) => "ake.config.endpoint_must_local_named_pipe_absolute_unix_soc",
        (Code::InvalidInput, "config", "semantic_enabled must be a boolean.") => {
            "ake.config.semantic_enabled_must_boolean"
        }
        (
            Code::InvalidInput,
            "config",
            "semantic_enabled needs embedding_model, the path of the embedding table.",
        ) => "ake.config.semantic_enabled_needs_embedding_model_path_embe",
        (Code::InvalidInput, "config", "command must be a non-empty string.") => {
            "ake.config.command_must_non_empty_string"
        }
        (Code::InvalidInput, "config", "Configuration file could not be read.") => {
            "ake.config.configuration_file_could_not_read"
        }
        (Code::InvalidInput, "hex", "Expected lowercase or uppercase hexadecimal.") => {
            "ake.hex.expected_lowercase_uppercase_hexadecimal"
        }
        (Code::InvalidInput, "credential", "Credential token must be 256 bits.") => {
            "ake.credential.credential_token_must_256_bits"
        }
        (Code::InvalidInput, "base64", "Base64 input must be padded groups of four.") => {
            "ake.base64.base64_input_must_padded_groups_four"
        }
        (Code::InvalidInput, "base64", "Base64 input contains a non-alphabet byte.") => {
            "ake.base64.base64_input_contains_non_alphabet_byte"
        }
        (Code::InvalidInput, "base64", "Base64 padding is misplaced.") => {
            "ake.base64.base64_padding_misplaced"
        }
        (Code::InvalidInput, "base64", "Base64 padding must be terminal.") => {
            "ake.base64.base64_padding_must_terminal"
        }
        (Code::InvalidInput, "evidence", "Encoding must be utf8 or base64.") => {
            "ake.evidence.encoding_must_utf8_base64"
        }
        (Code::Unavailable, "random", "Operating system random source failed.") => {
            "ake.random.operating_system_random_source_rejected"
        }
        (Code::InvalidInput, "classification", "Classification is not recognized.") => {
            "ake.classification.classification_not_recognized"
        }
        (Code::InvalidInput, "evidence", "Evidence namespace does not match the operation.") => {
            "ake.evidence.evidence_namespace_does_not_match_operation"
        }
        (Code::InvalidInput, "evidence", "Evidence body length is outside the schema.") => {
            "ake.evidence.evidence_body_length_outside_schema"
        }
        (Code::InvalidInput, "evidence", "Decoded evidence exceeds 4 MiB.") => {
            "ake.evidence.decoded_evidence_exceeds_4_mib"
        }
        (
            Code::InvalidInput,
            "capture",
            "Evidence matches a credential pattern and was not stored.",
        ) => "ake.capture.evidence_matches_credential_pattern_not_stored",
        (Code::InvalidInput, "evidence", "Evidence digest does not match the body.") => {
            "ake.evidence.evidence_digest_does_not_match_body"
        }
        (Code::InvalidInput, "evidence", "Media type length is invalid.") => {
            "ake.evidence.media_type_length_rejected"
        }
        (Code::InvalidInput, "evidence", "Source kind is not recognized.") => {
            "ake.evidence.source_kind_not_recognized"
        }
        (Code::InvalidInput, "evidence", "Source URI length is invalid.") => {
            "ake.evidence.source_uri_length_rejected"
        }
        (Code::InvalidInput, "evidence", "source_version must be a short string or null.") => {
            "ake.evidence.source_version_must_short_string_null"
        }
        (Code::InvalidInput, "object", "object_type does not match the operation.") => {
            "ake.object.object_type_does_not_match_operation"
        }
        (Code::InvalidInput, "embedding", "tokenizer.json has no WordPiece vocabulary.") => {
            "ake.embedding.tokenizer_json_has_no_wordpiece_vocabulary"
        }
        (Code::InvalidInput, "embedding", "tokenizer.json has a token id out of range.") => {
            "ake.embedding.tokenizer_json_has_token_id_out_range"
        }
        (Code::InvalidInput, "embedding", "tokenizer.json has no [UNK] token.") => {
            "ake.embedding.tokenizer_json_has_no_unk_token"
        }
        (
            Code::CorruptData,
            "embedding",
            "The embedding model does not fit its tokenizer: expected one int8 row and one scale per token.",
        ) => "ake.embedding.embedding_model_does_not_fit_tokenizer_expected",
        (Code::InvalidInput, "json", "JSON input exceeds 8 MiB.") => {
            "ake.json.json_input_exceeds_8_mib"
        }
        (Code::InvalidInput, "json", "JSON must not start with a BOM.") => {
            "ake.json.json_must_not_start_bom"
        }
        (Code::InvalidInput, "json", "JSON must be valid UTF-8.") => {
            "ake.json.json_must_valid_utf_8"
        }
        (Code::InvalidInput, "json", "JSON input is empty.") => "ake.json.json_input_empty",
        (Code::InvalidInput, "json", "JSON input has trailing data.") => {
            "ake.json.json_input_has_trailing_data"
        }
        (Code::InvalidInput, "json", "JSON exceeds depth 64.") => "ake.json.json_exceeds_depth_64",
        (Code::InvalidInput, "json", "JSON value is missing or invalid.") => {
            "ake.json.json_value_missing_rejected"
        }
        (Code::InvalidInput, "json", "JSON literal is invalid.") => {
            "ake.json.json_literal_rejected"
        }
        (Code::InvalidInput, "json", "JSON numbers reject leading zeros.") => {
            "ake.json.json_numbers_reject_leading_zeros"
        }
        (Code::InvalidInput, "json", "JSON number is invalid.") => "ake.json.json_number_rejected",
        (Code::InvalidInput, "json", "Only finite integers are accepted.") => {
            "ake.json.only_finite_integers_accepted"
        }
        (Code::InvalidInput, "json", "JSON integer is outside i64.") => {
            "ake.json.json_integer_outside_i64"
        }
        (Code::InvalidInput, "json", "JSON string must be quoted.") => {
            "ake.json.json_string_must_quoted"
        }
        (Code::InvalidInput, "json", "JSON string is unterminated.") => {
            "ake.json.json_string_unterminated"
        }
        (Code::InvalidInput, "json", "JSON string contains a raw control character.") => {
            "ake.json.json_string_contains_raw_control_character"
        }
        (Code::InvalidInput, "json", "JSON string escape is invalid.") => {
            "ake.json.json_string_escape_rejected"
        }
        (Code::InvalidInput, "json", "JSON surrogate pair is incomplete.") => {
            "ake.json.json_surrogate_pair_incomplete"
        }
        (Code::InvalidInput, "json", "JSON surrogate pair is invalid.") => {
            "ake.json.json_surrogate_pair_rejected"
        }
        (Code::InvalidInput, "json", "JSON unicode escape is invalid.") => {
            "ake.json.json_unicode_escape_rejected"
        }
        (Code::InvalidInput, "json", "JSON lone surrogate is invalid.") => {
            "ake.json.json_lone_surrogate_rejected"
        }
        (Code::InvalidInput, "json", "JSON unicode escape is truncated.") => {
            "ake.json.json_unicode_escape_truncated"
        }
        (Code::InvalidInput, "json", "JSON array requires commas.") => {
            "ake.json.json_array_requires_commas"
        }
        (Code::InvalidInput, "json", "JSON array rejects trailing commas.") => {
            "ake.json.json_array_rejects_trailing_commas"
        }
        (Code::InvalidInput, "json", "JSON object requires commas.") => {
            "ake.json.json_object_requires_commas"
        }
        (Code::InvalidInput, "json", "JSON object rejects trailing commas.") => {
            "ake.json.json_object_rejects_trailing_commas"
        }
        (Code::InvalidInput, "json", "JSON object member name must be a string.") => {
            "ake.json.json_object_member_name_must_string"
        }
        (Code::InvalidInput, "json", "JSON object rejects duplicate members.") => {
            "ake.json.json_object_rejects_duplicate_members"
        }
        (Code::InvalidInput, "json", "JSON object member requires a colon.") => {
            "ake.json.json_object_member_requires_colon"
        }
        (
            Code::Conflict,
            "broker",
            "The broker accepted the owner credential. Ownership was not cleared.",
        ) => "ake.broker.broker_accepted_owner_credential_ownership_not_c",
        (
            Code::Conflict,
            "broker",
            "Broker lock identity is unreadable. Ownership was not cleared.",
        ) => "ake.broker.broker_lock_identity_unreadable_ownership_not_cl",
        (Code::Conflict, "broker", "The broker is running. Stop it before this operation.") => {
            "ake.broker.broker_running_stop_before_operation"
        }
        (
            Code::Conflict,
            "broker",
            "Broker lock identity is not proven. Ownership was not cleared.",
        ) => "ake.broker.broker_lock_identity_not_proven_ownership_not_cl",
        (
            Code::Conflict,
            "broker",
            "Broker endpoint did not accept an authenticated probe. Ownership was not cleared.",
        ) => "ake.broker.broker_endpoint_did_not_accept_authenticated_pro",
        (
            Code::Conflict,
            "broker",
            "Broker endpoint did not authenticate the owner. Ownership was not cleared.",
        ) => "ake.broker.broker_endpoint_did_not_authenticate_owner_owner",
        (Code::Unavailable, "broker", "The broker did not accept the credential.") => {
            "ake.broker.broker_did_not_accept_credential"
        }
        (Code::Unavailable, "broker", "Admission is full.") => "ake.broker.admission_full",
        (Code::Unavailable, "broker", "The frame read deadline expired.") => {
            "ake.broker.frame_read_timeout"
        }
        (Code::Unavailable, "broker", "The frame write deadline expired.") => {
            "ake.broker.frame_write_timeout"
        }
        (Code::InvalidInput, "broker", "Unsupported protocol version.") => {
            "ake.broker.unsupported_protocol_version"
        }
        (Code::InvalidInput, "broker", "The first frame must authenticate.") => {
            "ake.broker.first_frame_must_authenticate"
        }
        (Code::InvalidInput, "broker", "Authentication is only valid as the first frame.") => {
            "ake.broker.authentication_only_valid_as_first_frame"
        }
        (Code::InvalidInput, "broker", "Payload must be an object.") => {
            "ake.broker.payload_must_object"
        }
        (Code::InvalidInput, "cli", "Give exactly one file path.") => {
            "ake.cli.give_exactly_one_file_path"
        }
        (
            Code::InvalidInput,
            "cli",
            "Say with --reason who named this deliverable or why the project ships it.",
        ) => "ake.cli.say_reason_who_named_deliverable_why_project_shi",
        (Code::InvalidInput, "credential", "output_file must name a file.") => {
            "ake.credential.output_file_must_name_file"
        }
        (Code::InvalidInput, "credential", "output_file must be absolute.") => {
            "ake.credential.output_file_must_absolute"
        }
        (Code::InvalidInput, "credential", "output_file must be valid Unicode.") => {
            "ake.credential.output_file_must_valid_unicode"
        }
        (Code::InvalidInput, "credential", "output_file must be a single line.") => {
            "ake.credential.output_file_must_single_line"
        }
        (Code::Conflict, "credential", "The credential output file already exists.") => {
            "ake.credential.credential_output_file_already_exists"
        }
        (
            Code::Conflict,
            "credential",
            "The credential output file is reserved by a pending credential.",
        ) => "ake.credential.credential_output_file_reserved_pending_credenti",
        (
            Code::Conflict,
            "credential",
            "The credential file exists and does not match the staged token.",
        ) => "ake.credential.credential_file_exists_does_not_match_staged_tok",
        (
            Code::CorruptData,
            "credential",
            "Published credential digest does not match the stage.",
        ) => "ake.credential.published_credential_digest_does_not_match_stage",
        (Code::InvalidInput, "credential", "Credential stage version is not supported.") => {
            "ake.credential.credential_stage_version_not_supported"
        }
        (Code::InvalidInput, "credential", "Credential stage is incomplete.") => {
            "ake.credential.credential_stage_incomplete"
        }
        (Code::InvalidInput, "credential", "Staged output_file must be absolute.") => {
            "ake.credential.staged_output_file_must_absolute"
        }
        (Code::CorruptData, "credential", "Credential stage digest does not match.") => {
            "ake.credential.credential_stage_digest_does_not_match"
        }
        (Code::CorruptData, "storage", "A stored row is shorter than its layout.") => {
            "ake.storage.stored_row_shorter_than_layout"
        }
        (Code::CorruptData, "storage", "Expected a text column.") => {
            "ake.storage.expected_text_column"
        }
        (Code::CorruptData, "storage", "Expected an integer column.") => {
            "ake.storage.expected_integer_column"
        }
        (Code::Internal, "storage", "A key column is null.") => "ake.storage.key_column_null",
        (Code::CorruptData, "storage", "A stored row does not match its layout.") => {
            "ake.storage.stored_row_does_not_match_layout"
        }
        (Code::CorruptData, "storage", "A stored key has a broken escape.") => {
            "ake.storage.stored_key_has_broken_escape"
        }
        (Code::CorruptData, "storage", "A stored key is not valid text.") => {
            "ake.storage.stored_key_not_valid_text"
        }
        (Code::Unavailable, "storage", "Storage operation failed.") => {
            "ake.storage.storage_operation_rejected"
        }
        (
            Code::Unavailable,
            "storage",
            "The store volume is lost; the next call starts a new broker once it is back.",
        ) => "ake.storage.store_volume_lost",
        (
            Code::Unavailable,
            "storage",
            "The store volume was lost during this write; it may still appear. Read the page before writing again.",
        ) => "ake.storage.store_volume_lost_write_uncertain",
        (Code::CorruptData, "storage", "A stored counter is malformed.") => {
            "ake.storage.stored_counter_malformed"
        }
        (Code::Internal, "storage", "Unknown index.") => "ake.storage.unknown_index",
        (Code::CorruptData, "storage", "A posting key is malformed.") => {
            "ake.storage.posting_key_malformed"
        }
        (Code::CorruptData, "storage", "An edge key is malformed.") => {
            "ake.storage.edge_key_malformed"
        }
        (Code::CorruptData, "storage", "A catalog key is malformed.") => {
            "ake.storage.catalog_key_malformed"
        }
        (Code::CorruptData, "storage", "A vector key is malformed.") => {
            "ake.storage.vector_key_malformed"
        }
        (Code::Conflict, "storage", "The write conflicted with stored state.") => {
            "ake.storage.write_conflicted_stored_state"
        }
        (Code::Conflict, "store", "The store already exists.") => "ake.store.store_already_exists",
        (Code::CorruptData, "store", "Stored schema version is not the supported version.") => {
            "ake.store.stored_schema_version_not_supported_version"
        }
        (
            Code::InvalidInput,
            "store",
            "The configured store does not exist. Read-only commands do not create it.",
        ) => "ake.store.configured_store_does_not_exist_read_only_comman",
        (Code::Unavailable, "storage", "The store writer has stopped.") => {
            "ake.storage.store_writer_has_stopped"
        }
        (Code::Internal, "storage", "The writer returned an unexpected value.") => {
            "ake.storage.writer_returned_unexpected_value"
        }
        (Code::Internal, "storage", "A write job failed unexpectedly.") => {
            "ake.storage.write_job_rejected_unexpectedly"
        }
        (Code::InvalidInput, "test", "abandon") => "ake.test.abandon",
        (
            Code::BudgetExceeded,
            "storage",
            "The request deadline elapsed while waiting to write.",
        ) => "ake.storage.request_deadline_elapsed_while_waiting_write",
        (Code::InvalidInput, "time", "Timestamps must be UTC whole seconds.") => {
            "ake.time.timestamps_must_utc_whole_seconds"
        }
        (Code::InvalidInput, "time", "Timestamp year is invalid.") => {
            "ake.time.timestamp_year_rejected"
        }
        (Code::InvalidInput, "time", "Timestamp month is invalid.") => {
            "ake.time.timestamp_month_rejected"
        }
        (Code::InvalidInput, "time", "Timestamp day is invalid.") => {
            "ake.time.timestamp_day_rejected"
        }
        (Code::InvalidInput, "time", "Timestamp hour is invalid.") => {
            "ake.time.timestamp_hour_rejected"
        }
        (Code::InvalidInput, "time", "Timestamp minute is invalid.") => {
            "ake.time.timestamp_minute_rejected"
        }
        (Code::InvalidInput, "time", "Timestamp second is invalid.") => {
            "ake.time.timestamp_second_rejected"
        }
        (Code::InvalidInput, "time", "Timestamp separators are invalid.") => {
            "ake.time.timestamp_separators_rejected"
        }
        (Code::InvalidInput, "time", "Timestamp fields are out of range.") => {
            "ake.time.timestamp_fields_out_range"
        }
        (Code::InvalidInput, "time", "Timestamp day is not a real calendar date.") => {
            "ake.time.timestamp_day_not_real_calendar_date"
        }
        (Code::InvalidInput, "time", "Timestamp arithmetic left the supported range.") => {
            "ake.time.timestamp_arithmetic_left_supported_range"
        }
        (Code::InvalidInput, "space", "space must be a string.") => "ake.space.space_must_string",
        (
            Code::InvalidInput,
            "space",
            "A space name is 1 to 64 characters of a-z, 0-9, '.', '_' or '-'.",
        ) => "ake.space.space_name_1_64_characters_z_0_9",
        (Code::InvalidInput, "key", "A page key is 1 to 256 characters with no whitespace.") => {
            "ake.key.page_key_1_256_characters_no_whitespace"
        }
        (Code::InvalidInput, "remember", "A title is 1 to 200 characters.") => {
            "ake.remember.title_1_200_characters"
        }
        (
            Code::InvalidInput,
            "remember",
            "replace is [old text, new text], and the old text is not empty.",
        ) => "ake.remember.replace_old_text_new_text_old_text_not_empty",
        (Code::InvalidInput, "remember", "Give the body, a replace or an append: one of them.") => {
            "ake.remember.give_body_replace_append_one_them"
        }
        (Code::InvalidInput, "remember", "A page cannot link to itself.") => {
            "ake.remember.page_cannot_link_itself"
        }
        (Code::InvalidInput, "remember", "source must be a non-empty string.") => {
            "ake.remember.source_must_non_empty_string"
        }
        (
            Code::InvalidInput,
            "remember",
            "checked says how the page was checked, in at most 2048 characters.",
        ) => "ake.remember.checked_says_how_page_checked_most_2048_characte",
        (Code::InvalidInput, "remember", "A body is 1 to 200000 characters.") => {
            "ake.remember.body_1_200000_characters"
        }
        (Code::InvalidInput, "forget", "A reason is required.") => "ake.forget.reason_required",
        (Code::CorruptData, "page", "A stored page is malformed.") => {
            "ake.page.stored_page_malformed"
        }
        (Code::InvalidInput, "get", "Give 1 to 32 page keys.") => "ake.get.give_1_32_page_keys",
        (Code::InvalidInput, "recall", "The hint memory is unavailable.") => {
            "ake.recall.hint_memory_unavailable"
        }
        (Code::InvalidInput, "recall", "Give 1 to 8 queries.") => "ake.recall.give_1_8_queries",
        (Code::InvalidInput, "recall", "strategy is auto, topk or hint.") => {
            "ake.recall.strategy_auto_topk_hint"
        }
        (Code::InvalidInput, "policy", "expected_policy_revision must be an integer.") => {
            "ake.policy.expected_policy_revision_must_integer"
        }
        (Code::InvalidInput, "policy", "policy_revision must be an integer.") => {
            "ake.policy.policy_revision_must_integer"
        }
        (Code::Conflict, "policy", "Policy revision is not the next revision.") => {
            "ake.policy.policy_revision_not_next_revision"
        }
        (Code::Conflict, "policy", "Namespace epoch or policy revision changed.") => {
            "ake.policy.namespace_epoch_policy_revision_changed"
        }
        (Code::InvalidInput, "credential", "namespace_id must be an identifier or null.") => {
            "ake.credential.namespace_id_must_identifier_null"
        }
        (Code::InvalidInput, "credential", "actions must be an array.") => {
            "ake.credential.actions_must_array"
        }
        (Code::InvalidInput, "credential", "Credential actions are outside the schema.") => {
            "ake.credential.credential_actions_outside_schema"
        }
        (Code::InvalidInput, "credential", "Action must be a string.") => {
            "ake.credential.action_must_string"
        }
        (Code::InvalidInput, "credential", "Action is unknown or duplicated.") => {
            "ake.credential.action_unknown_duplicated"
        }
        (
            Code::Unavailable,
            "credential",
            "The credential committed but its file is not published yet. Replay the same idempotency key or restart the broker.",
        ) => "ake.credential.credential_committed_but_file_not_published_yet",
        (Code::Conflict, "compile", "The compilation plan was already consumed.") => {
            "ake.compile.compilation_plan_already_consumed"
        }
        (Code::Conflict, "compile", "The commit batch does not match the prepared plan.") => {
            "ake.compile.commit_batch_does_not_match_prepared_plan"
        }
        (Code::InvalidInput, "compile", "Evidence id must be a string.") => {
            "ake.compile.evidence_id_must_string"
        }
        (Code::InvalidInput, "compile", "Record id must be a string.") => {
            "ake.compile.record_id_must_string"
        }
        (Code::InvalidInput, "commit", "A commit batch is empty.") => {
            "ake.commit.commit_batch_empty"
        }
        (Code::InvalidInput, "commit", "policy_revision must be an integer.") => {
            "ake.commit.policy_revision_must_integer"
        }
        (Code::Conflict, "commit", "Namespace epoch or policy revision changed.") => {
            "ake.commit.namespace_epoch_policy_revision_changed"
        }
        (Code::Conflict, "identity", "Identifier is already used in this namespace.") => {
            "ake.identity.identifier_already_used_namespace"
        }
        (Code::InvalidInput, "withdrawal", "Withdrawal reason is required.") => {
            "ake.withdrawal.withdrawal_reason_required"
        }
        (Code::Conflict, "withdrawal", "Evidence cannot be withdrawn.") => {
            "ake.withdrawal.evidence_cannot_withdrawn"
        }
        (Code::InvalidInput, "revision", "revision_number must be an integer.") => {
            "ake.revision.revision_number_must_integer"
        }
        (Code::InvalidInput, "revision", "parent_revision_id is invalid.") => {
            "ake.revision.parent_revision_id_rejected"
        }
        (
            Code::InvalidInput,
            "capture",
            "Revision matches a credential pattern and was not stored.",
        ) => "ake.capture.revision_matches_credential_pattern_not_stored",
        (Code::InvalidInput, "revision", "Revision digest does not match the body.") => {
            "ake.revision.revision_digest_does_not_match_body"
        }
        (Code::Conflict, "revision", "A new record requires an empty head.") => {
            "ake.revision.new_record_requires_empty_head"
        }
        (Code::Conflict, "revision", "The record head does not exist.") => {
            "ake.revision.record_head_does_not_exist"
        }
        (Code::Conflict, "revision", "Revision does not extend the current head.") => {
            "ake.revision.revision_does_not_extend_current_head"
        }
        (Code::Conflict, "revision", "The record key is already owned.") => {
            "ake.revision.record_key_already_owned"
        }
        (Code::InvalidInput, "revision", "A revision cites at least one evidence item.") => {
            "ake.revision.revision_cites_least_one_evidence_item"
        }
        (Code::InvalidInput, "revision", "Citation evidence is not in this namespace.") => {
            "ake.revision.citation_evidence_not_namespace"
        }
        (Code::InvalidInput, "revision", "Citation digest is not current evidence.") => {
            "ake.revision.citation_digest_not_current_evidence"
        }
        (Code::InvalidInput, "revision", "Revision classification is weaker than its sources.") => {
            "ake.revision.revision_classification_weaker_than_sources"
        }
        (Code::Conflict, "revision", "Parent revision is missing.") => {
            "ake.revision.parent_revision_missing"
        }
        (Code::InvalidInput, "revision", "Revision classification is weaker than its parent.") => {
            "ake.revision.revision_classification_weaker_than_parent"
        }
        (Code::InvalidInput, "revision", "dependencies must be an array.") => {
            "ake.revision.dependencies_must_array"
        }
        (Code::InvalidInput, "revision", "input_revisions must be an array.") => {
            "ake.revision.input_revisions_must_array"
        }
        (Code::InvalidInput, "revision", "Causal dependency graph is cyclic.") => {
            "ake.revision.causal_dependency_graph_cyclic"
        }
        (Code::InvalidInput, "record", "history must be a boolean.") => {
            "ake.record.history_must_boolean"
        }
        (Code::InvalidInput, "record", "Historical revision access requires history mode.") => {
            "ake.record.historical_revision_access_requires_history_mode"
        }
        (Code::InvalidInput, "record", "Record lookup needs a key, record id, or revision id.") => {
            "ake.record.record_lookup_needs_key_record_id_revision_id"
        }
        (Code::Conflict, "query", "Generation epoch does not match this namespace.") => {
            "ake.query.generation_epoch_does_not_match_namespace"
        }
        (Code::InvalidInput, "query", "Query strategy is not recognized.") => {
            "ake.query.query_strategy_not_recognized"
        }
        (Code::Conflict, "revision", "The record head changed.") => {
            "ake.revision.record_head_changed"
        }
        (Code::InvalidInput, "generalize", "Source and target namespaces must differ.") => {
            "ake.generalize.source_target_namespaces_must_differ"
        }
        (Code::InvalidInput, "generalize", "Sanitized content still contains source identity.") => {
            "ake.generalize.sanitized_content_still_contains_source_identity"
        }
        (Code::InvalidInput, "generalize", "Sanitized content still contains a source digest.") => {
            "ake.generalize.sanitized_content_still_contains_source_digest"
        }
        (Code::InvalidInput, "maintain", "expire_days is 1 to 3650.") => {
            "ake.maintain.expire_days_1_3650"
        }
        (Code::InvalidInput, "maintain", "Space main holds knowledge and is never expired.") => {
            "ake.maintain.space_main_holds_knowledge_never_expired"
        }
        (Code::CorruptData, "maintain", "A repair job names a record that does not exist.") => {
            "ake.maintain.repair_job_names_record_does_not_exist"
        }
        (Code::InvalidInput, "export", "destination must be absolute.") => {
            "ake.export.destination_must_absolute"
        }
        (Code::InvalidInput, "import", "Import input is not a knowledge bundle.") => {
            "ake.import.import_input_not_knowledge_bundle"
        }
        (Code::Conflict, "import", "Import destination is not an empty namespace.") => {
            "ake.import.import_destination_not_empty_namespace"
        }
        (Code::InvalidInput, "backup", "destination must be absolute.") => {
            "ake.backup.destination_must_absolute"
        }
        (Code::InvalidInput, "restore", "Backup object type is not recognized.") => {
            "ake.restore.backup_object_type_not_recognized"
        }
        (Code::CorruptData, "restore", "Backup digest does not match its content.") => {
            "ake.restore.backup_digest_does_not_match_content"
        }
        (Code::InvalidInput, "restore", "Backup credentials are missing.") => {
            "ake.restore.backup_credentials_missing"
        }
        (Code::Conflict, "restore", "Restore target already contains a database.") => {
            "ake.restore.restore_target_already_contains_database"
        }
        (Code::InvalidInput, "migrate", "source_version must be an integer.") => {
            "ake.migrate.source_version_must_integer"
        }
        (Code::InvalidInput, "migrate", "target_version must be an integer.") => {
            "ake.migrate.target_version_must_integer"
        }
        (Code::InvalidInput, "migrate", "Only schema version 1 is implemented.") => {
            "ake.migrate.only_schema_version_1_implemented"
        }
        (Code::CorruptData, "migrate", "Migration backup failed its digest check.") => {
            "ake.migrate.migration_backup_rejected_digest_check"
        }
        (Code::Conflict, "output", "The destination already exists.") => {
            "ake.output.destination_already_exists"
        }
        (Code::InvalidInput, "output", "The destination names no file.") => {
            "ake.output.destination_names_no_file"
        }
        (Code::Conflict, "commit", "The read set is no longer current.") => {
            "ake.commit.read_set_no_longer_current"
        }
        (Code::InvalidInput, "commit", "expected head is invalid.") => {
            "ake.commit.expected_head_rejected"
        }
        (Code::Conflict, "commit", "An expected record head changed.") => {
            "ake.commit.expected_record_head_changed"
        }
        (Code::Conflict, "idempotency", "The idempotency key has expired.") => {
            "ake.idempotency.idempotency_key_has_expired"
        }
        (Code::Conflict, "idempotency", "The idempotency key was used with different content.") => {
            "ake.idempotency.idempotency_key_used_different_content"
        }
        (Code::InvalidInput, "policy", "Default classification cannot be public.") => {
            "ake.policy.default_classification_cannot_public"
        }
        (Code::InvalidInput, "policy", "grants must be an array.") => {
            "ake.policy.grants_must_array_2"
        }
        (Code::InvalidInput, "policy", "actions must be an array.") => {
            "ake.policy.actions_must_array"
        }
        (Code::InvalidInput, "policy", "A grant needs at least one action.") => {
            "ake.policy.grant_needs_least_one_action"
        }
        (Code::InvalidInput, "revision", "Revision namespace does not match the batch.") => {
            "ake.revision.revision_namespace_does_not_match_batch"
        }
        (Code::InvalidInput, "revision", "Revision kind is not recognized.") => {
            "ake.revision.revision_kind_not_recognized"
        }
        (Code::InvalidInput, "revision", "Revision lifecycle is not recognized.") => {
            "ake.revision.revision_lifecycle_not_recognized"
        }
        (Code::InvalidInput, "revision", "change_reason is required.") => {
            "ake.revision.change_reason_required"
        }
        (Code::InvalidInput, "revision", "aliases must be at most 16 short strings.") => {
            "ake.revision.aliases_must_most_16_short_strings"
        }
        (Code::InvalidInput, "revision", "compiled must be a boolean.") => {
            "ake.revision.compiled_must_boolean"
        }
        (Code::InvalidInput, "revision", "compilation does not match the compiled flag.") => {
            "ake.revision.compilation_does_not_match_compiled_flag"
        }
        (Code::CapabilityUnavailable, "query", "Semantic retrieval is not enabled.") => {
            "ake.query.semantic_retrieval_not_enabled"
        }
        (Code::Unavailable, "query", "The requested generation is not visible yet.") => {
            "ake.query.requested_generation_not_visible_yet"
        }
        (Code::BudgetExceeded, "query", "The result cannot fit the byte budget.") => {
            "ake.query.result_cannot_fit_byte_budget"
        }
        (Code::AccessDenied, "credential", "Operation is not granted.") => {
            "ake.credential.operation_not_granted"
        }
        (Code::AccessDenied, "serve", "Operation is not granted.") => {
            "ake.serve.operation_not_granted"
        }
        (Code::AccessDenied, "admin", "Operation is not granted.") => {
            "ake.admin.operation_not_granted"
        }
        (Code::NotFound, "namespace", "Record is not available.") => {
            "ake.namespace.record_not_available"
        }
        (Code::AccessDenied, "namespace", "Operation is not granted.") => {
            "ake.namespace.operation_not_granted"
        }
        (Code::NotFound, "space", "Record is not available.") => "ake.space.record_not_available",
        (Code::NotFound, "page", "Record is not available.") => "ake.page.record_not_available",
        (Code::NotFound, "credential", "Record is not available.") => {
            "ake.credential.record_not_available"
        }
        (Code::NotFound, "compile", "Record is not available.") => {
            "ake.compile.record_not_available"
        }
        (Code::NotFound, "withdrawal", "Record is not available.") => {
            "ake.withdrawal.record_not_available"
        }
        (Code::AccessDenied, "record", "Operation is not granted.") => {
            "ake.record.operation_not_granted"
        }
        (Code::NotFound, "record", "Record is not available.") => "ake.record.record_not_available",
        (Code::NotFound, "revision", "Record is not available.") => {
            "ake.revision.record_not_available"
        }
        (Code::AccessDenied, "generalize", "Operation is not granted.") => {
            "ake.generalize.operation_not_granted"
        }
        (Code::NotFound, "generalize", "Record is not available.") => {
            "ake.generalize.record_not_available"
        }
        (Code::AccessDenied, "restore", "Operation is not granted.") => {
            "ake.restore.operation_not_granted"
        }
        _ => dynamic(stage, message).unwrap_or_else(|| fallback(class, stage)),
    }
}

fn dynamic(_stage: &str, message: &str) -> Option<&'static str> {
    if message.starts_with("Unknown environment variable ") {
        return Some("ake.cli.unknown_environment_variable");
    }
    if message.contains("Unknown flag ") {
        return Some("ake.cli.flag_unknown");
    }
    if message.contains(" requires a value.") {
        return Some("ake.cli.flag_missing_value");
    }
    if message.contains(" takes a whole number.") {
        return Some("ake.cli.not_integer");
    }
    if message.contains("--body-file could not be read:") {
        return Some("ake.cli.file_unreadable");
    }
    if message.contains(" is outside the allowed range.") {
        return Some("ake.config.out_of_range");
    }
    if message.contains(" must be an absolute path.") {
        return Some("ake.config.path_not_absolute");
    }
    if message.contains(" must be an integer.") {
        return Some("ake.input.not_integer");
    }
    if message.contains(" must be a string or null.") {
        return Some("ake.input.not_string_or_null");
    }
    if message.contains(" must be an object or null.") {
        return Some("ake.input.not_object_or_null");
    }
    if message.contains("A link relation is one of:") {
        return Some("ake.remember.relation_rejected");
    }
    if message.contains("Linked page ") {
        return Some("ake.remember.link_missing");
    }
    if message.contains("kind is one of:") {
        return Some("ake.remember.kind_rejected");
    }
    if message.contains(" has no section \"") {
        return Some("ake.section.heading_missing");
    }
    if message.contains(" sections for \"") {
        return Some("ake.section.heading_repeated");
    }
    if message.contains(" does not hold the text to replace.") {
        return Some("ake.remember.replace_missing");
    }
    if message.contains(" holds the text to replace ") {
        return Some("ake.remember.replace_repeated");
    }
    if message.contains(" is a new page: give it a title.") {
        return Some("ake.remember.title_required");
    }
    if message.contains(" is a new page: give its whole body.") {
        return Some("ake.remember.body_required");
    }
    if message.contains("Unknown column ") {
        return Some("ake.storage.column_unknown");
    }
    if message.contains(" must be an array.") {
        return Some("ake.input.not_array");
    }
    if message.contains(" holds non-empty strings.") {
        return Some("ake.input.not_nonempty_strings");
    }
    if message.contains("Missing field ") {
        return Some("ake.input.field_missing");
    }
    if message.contains("Unknown field ") {
        return Some("ake.input.field_unknown");
    }
    if message.contains(" must be a string.") {
        return Some("ake.input.not_string");
    }
    if message.contains("Broker process ") {
        return Some("ake.broker.process_inaccessible");
    }
    if message.contains("Broker endpoint is inaccessible") {
        return Some("ake.broker.endpoint_inaccessible");
    }
    if message.contains("The local broker is not accepting connections") {
        return Some("ake.broker.unreachable");
    }
    None
}

#[allow(clippy::cognitive_complexity)]
fn fallback(class: Code, stage: &str) -> &'static str {
    match (class, stage) {
        (Code::AccessDenied, "admin") => "ake.admin.not_granted",
        (Code::AccessDenied, "credential") => "ake.credential.not_granted",
        (Code::AccessDenied, "generalize") => "ake.generalize.not_granted",
        (Code::AccessDenied, "namespace") => "ake.namespace.not_granted",
        (Code::AccessDenied, "record") => "ake.record.not_granted",
        (Code::AccessDenied, "restore") => "ake.restore.not_granted",
        (Code::AccessDenied, "serve") => "ake.serve.not_granted",
        (Code::BudgetExceeded, "query") => "ake.query.budget_exceeded",
        (Code::BudgetExceeded, "storage") => "ake.storage.budget_exceeded",
        (Code::CapabilityUnavailable, "query") => "ake.query.unavailable",
        (Code::Conflict, "broker") => "ake.broker.state_refused",
        (Code::Conflict, "commit") => "ake.commit.state_refused",
        (Code::Conflict, "compile") => "ake.compile.state_refused",
        (Code::Conflict, "credential") => "ake.credential.state_refused",
        (Code::Conflict, "idempotency") => "ake.idempotency.state_refused",
        (Code::Conflict, "identity") => "ake.identity.state_refused",
        (Code::Conflict, "import") => "ake.import.state_refused",
        (Code::Conflict, "output") => "ake.output.state_refused",
        (Code::Conflict, "policy") => "ake.policy.state_refused",
        (Code::Conflict, "query") => "ake.query.state_refused",
        (Code::Conflict, "restore") => "ake.restore.state_refused",
        (Code::Conflict, "revision") => "ake.revision.state_refused",
        (Code::Conflict, "storage") => "ake.storage.state_refused",
        (Code::Conflict, "store") => "ake.store.state_refused",
        (Code::Conflict, "withdrawal") => "ake.withdrawal.state_refused",
        (Code::CorruptData, "credential") => "ake.credential.data_corrupt",
        (Code::CorruptData, "embedding") => "ake.embedding.data_corrupt",
        (Code::CorruptData, "maintain") => "ake.maintain.data_corrupt",
        (Code::CorruptData, "migrate") => "ake.migrate.data_corrupt",
        (Code::CorruptData, "page") => "ake.page.data_corrupt",
        (Code::CorruptData, "restore") => "ake.restore.data_corrupt",
        (Code::CorruptData, "storage") => "ake.storage.data_corrupt",
        (Code::CorruptData, "store") => "ake.store.data_corrupt",
        (Code::Internal, "storage") => "ake.storage.invariant_broken",
        (Code::InvalidInput, "backup") => "ake.backup.input_rejected",
        (Code::InvalidInput, "base64") => "ake.base64.input_rejected",
        (Code::InvalidInput, "broker") => "ake.broker.input_rejected",
        (Code::InvalidInput, "capture") => "ake.capture.input_rejected",
        (Code::InvalidInput, "classification") => "ake.classification.input_rejected",
        (Code::InvalidInput, "cli") => "ake.cli.input_rejected",
        (Code::InvalidInput, "commit") => "ake.commit.input_rejected",
        (Code::InvalidInput, "compile") => "ake.compile.input_rejected",
        (Code::InvalidInput, "config") => "ake.config.input_rejected",
        (Code::InvalidInput, "credential") => "ake.credential.input_rejected",
        (Code::InvalidInput, "embedding") => "ake.embedding.input_rejected",
        (Code::InvalidInput, "evidence") => "ake.evidence.input_rejected",
        (Code::InvalidInput, "export") => "ake.export.input_rejected",
        (Code::InvalidInput, "forget") => "ake.forget.input_rejected",
        (Code::InvalidInput, "generalize") => "ake.generalize.input_rejected",
        (Code::InvalidInput, "get") => "ake.get.input_rejected",
        (Code::InvalidInput, "hex") => "ake.hex.input_rejected",
        (Code::InvalidInput, "import") => "ake.import.input_rejected",
        (Code::InvalidInput, "input") => "ake.input.input_rejected",
        (Code::InvalidInput, "json") => "ake.json.input_rejected",
        (Code::InvalidInput, "key") => "ake.key.input_rejected",
        (Code::InvalidInput, "maintain") => "ake.maintain.input_rejected",
        (Code::InvalidInput, "migrate") => "ake.migrate.input_rejected",
        (Code::InvalidInput, "namespace") => "ake.namespace.input_rejected",
        (Code::InvalidInput, "object") => "ake.object.input_rejected",
        (Code::InvalidInput, "output") => "ake.output.input_rejected",
        (Code::InvalidInput, "policy") => "ake.policy.input_rejected",
        (Code::InvalidInput, "query") => "ake.query.input_rejected",
        (Code::InvalidInput, "recall") => "ake.recall.input_rejected",
        (Code::InvalidInput, "record") => "ake.record.input_rejected",
        (Code::InvalidInput, "remember") => "ake.remember.input_rejected",
        (Code::InvalidInput, "request") => "ake.request.input_rejected",
        (Code::InvalidInput, "restore") => "ake.restore.input_rejected",
        (Code::InvalidInput, "revision") => "ake.revision.input_rejected",
        (Code::InvalidInput, "space") => "ake.space.input_rejected",
        (Code::InvalidInput, "store") => "ake.store.input_rejected",
        (Code::InvalidInput, "test") => "ake.test.input_rejected",
        (Code::InvalidInput, "time") => "ake.time.input_rejected",
        (Code::InvalidInput, "withdrawal") => "ake.withdrawal.input_rejected",
        (Code::NotFound, "compile") => "ake.compile.missing",
        (Code::NotFound, "credential") => "ake.credential.missing",
        (Code::NotFound, "generalize") => "ake.generalize.missing",
        (Code::NotFound, "namespace") => "ake.namespace.missing",
        (Code::NotFound, "page") => "ake.page.missing",
        (Code::NotFound, "record") => "ake.record.missing",
        (Code::NotFound, "revision") => "ake.revision.missing",
        (Code::NotFound, "space") => "ake.space.missing",
        (Code::NotFound, "withdrawal") => "ake.withdrawal.missing",
        (Code::Unavailable, "broker") => "ake.broker.os_rejected",
        (Code::Unavailable, "credential") => "ake.credential.os_rejected",
        (Code::Unavailable, "query") => "ake.query.os_rejected",
        (Code::Unavailable, "random") => "ake.random.os_rejected",
        (Code::Unavailable, "storage") => "ake.storage.os_rejected",
        (Code::InvalidInput, _) => "ake.internal.input_rejected",
        (Code::AccessDenied, _) => "ake.internal.not_granted",
        (Code::NotFound, _) => "ake.internal.missing",
        (Code::Conflict, _) => "ake.internal.state_refused",
        (Code::Unavailable, _) => "ake.internal.os_rejected",
        (Code::CorruptData, _) => "ake.internal.data_corrupt",
        (Code::CapabilityUnavailable, _) => "ake.internal.unavailable",
        (Code::BudgetExceeded, _) => "ake.internal.budget_exceeded",
        (Code::Internal, _) => "ake.internal.invariant_broken",
    }
}

pub fn exit_of(code: &str) -> i32 {
    for item in ALL {
        if item.code == code {
            return item.exit;
        }
    }
    1
}

pub static ALL: &[Registered] = &[
    Registered {
        code: "ake.broker.connection_denied",
        exit: 4,
        meaning: "The broker connection was denied.",
    },
    Registered {
        code: "ake.cli.read_only_command_required",
        exit: 2,
        meaning: "--read-only requires recall, get, index or resume.",
    },
    Registered {
        code: "ake.cli.read_only_config_override",
        exit: 2,
        meaning: "--read-only uses the installed configuration.",
    },
    Registered {
        code: "ake.config.installed_config_required",
        exit: 2,
        meaning: "--read-only needs the configuration beside ake.",
    },
    Registered {
        code: "ake.cli.give_body_file_not_both",
        exit: 2,
        meaning: "Give --body or --body-file, not both.",
    },
    Registered {
        code: "ake.cli.give_exactly_one_page_key",
        exit: 2,
        meaning: "Give exactly one page key.",
    },
    Registered {
        code: "ake.cli.say_what_task_question",
        exit: 2,
        meaning: "Say what the task or question is.",
    },
    Registered {
        code: "ake.cli.give_least_one_page_key",
        exit: 2,
        meaning: "Give at least one page key.",
    },
    Registered {
        code: "ake.cli.give_most_one_key_prefix",
        exit: 2,
        meaning: "Give at most one key prefix.",
    },
    Registered {
        code: "ake.cli.no_aliases_no_links_take_place_alias_link",
        exit: 2,
        meaning: "--no-aliases and --no-links take the place of --alias and --link.",
    },
    Registered {
        code: "ake.cli.link_takes_relation_key",
        exit: 2,
        meaning: "--link takes <relation>:<key>.",
    },
    Registered {
        code: "ake.broker.start_failed",
        exit: 6,
        meaning: "The broker did not start. Run `ake broker diagnose`, and `ake store init` on a new machine.",
    },
    Registered {
        code: "ake.store.data_root_not_empty",
        exit: 3,
        meaning: "The data root is not empty.",
    },
    Registered {
        code: "ake.credential.credential_file_already_exists",
        exit: 3,
        meaning: "The credential file already exists.",
    },
    Registered {
        code: "ake.store.data_root_holds_database_never_initialized_remov",
        exit: 3,
        meaning: "The data root holds a database that was never initialized. Remove the data root and run store init again.",
    },
    Registered {
        code: "ake.credential.recovered_credential_not_owner_credential",
        exit: 3,
        meaning: "The recovered credential is not an owner credential.",
    },
    Registered {
        code: "ake.credential.stored_credential_digest_does_not_match_stage",
        exit: 1,
        meaning: "Stored credential digest does not match the stage.",
    },
    Registered {
        code: "ake.credential.stored_actions_rejected",
        exit: 1,
        meaning: "Stored actions are invalid.",
    },
    Registered {
        code: "ake.credential.stored_action_rejected",
        exit: 1,
        meaning: "Stored action is invalid.",
    },
    Registered {
        code: "ake.credential.stored_action_not_contract",
        exit: 1,
        meaning: "Stored action is not in the contract.",
    },
    Registered {
        code: "ake.credential.credential_scope_rejected",
        exit: 1,
        meaning: "Credential scope is invalid.",
    },
    Registered {
        code: "ake.request.operation_not_recognized",
        exit: 2,
        meaning: "Operation is not recognized.",
    },
    Registered {
        code: "ake.policy.grants_must_array",
        exit: 2,
        meaning: "Grants must be an array.",
    },
    Registered {
        code: "ake.namespace.namespace_does_not_match_payload_namespace_id",
        exit: 2,
        meaning: "--namespace-id does not match the payload namespace_id.",
    },
    Registered {
        code: "ake.config.missing",
        exit: 2,
        meaning: "No configuration: pass --config, set AKE_CONFIG_PATH, or install with tools/install.py.",
    },
    Registered {
        code: "ake.input.input_path_must_absolute",
        exit: 2,
        meaning: "--payload-file path must be absolute or '-'.",
    },
    Registered {
        code: "ake.restore.backup_path_must_absolute",
        exit: 2,
        meaning: "backup_path must be absolute.",
    },
    Registered {
        code: "ake.cli.command_not_recognized",
        exit: 2,
        meaning: "Command is not recognized.",
    },
    Registered {
        code: "ake.config.configuration_path_must_absolute",
        exit: 2,
        meaning: "Configuration path must be absolute.",
    },
    Registered {
        code: "ake.config.unsupported_configuration_schema",
        exit: 2,
        meaning: "Unsupported configuration schema.",
    },
    Registered {
        code: "ake.config.endpoint_must_local_named_pipe_absolute_unix_soc",
        exit: 2,
        meaning: "Endpoint must be a local named pipe or an absolute unix socket.",
    },
    Registered {
        code: "ake.config.semantic_enabled_must_boolean",
        exit: 2,
        meaning: "semantic_enabled must be a boolean.",
    },
    Registered {
        code: "ake.config.semantic_enabled_needs_embedding_model_path_embe",
        exit: 2,
        meaning: "semantic_enabled needs embedding_model, the path of the embedding table.",
    },
    Registered {
        code: "ake.config.command_must_non_empty_string",
        exit: 2,
        meaning: "command must be a non-empty string.",
    },
    Registered {
        code: "ake.config.configuration_file_could_not_read",
        exit: 2,
        meaning: "Configuration file could not be read.",
    },
    Registered {
        code: "ake.hex.expected_lowercase_uppercase_hexadecimal",
        exit: 2,
        meaning: "Expected lowercase or uppercase hexadecimal.",
    },
    Registered {
        code: "ake.credential.credential_token_must_256_bits",
        exit: 2,
        meaning: "Credential token must be 256 bits.",
    },
    Registered {
        code: "ake.base64.base64_input_must_padded_groups_four",
        exit: 2,
        meaning: "Base64 input must be padded groups of four.",
    },
    Registered {
        code: "ake.base64.base64_input_contains_non_alphabet_byte",
        exit: 2,
        meaning: "Base64 input contains a non-alphabet byte.",
    },
    Registered {
        code: "ake.base64.base64_padding_misplaced",
        exit: 2,
        meaning: "Base64 padding is misplaced.",
    },
    Registered {
        code: "ake.base64.base64_padding_must_terminal",
        exit: 2,
        meaning: "Base64 padding must be terminal.",
    },
    Registered {
        code: "ake.evidence.encoding_must_utf8_base64",
        exit: 2,
        meaning: "Encoding must be utf8 or base64.",
    },
    Registered {
        code: "ake.random.operating_system_random_source_rejected",
        exit: 6,
        meaning: "Operating system random source failed.",
    },
    Registered {
        code: "ake.classification.classification_not_recognized",
        exit: 2,
        meaning: "Classification is not recognized.",
    },
    Registered {
        code: "ake.evidence.evidence_namespace_does_not_match_operation",
        exit: 2,
        meaning: "Evidence namespace does not match the operation.",
    },
    Registered {
        code: "ake.evidence.evidence_body_length_outside_schema",
        exit: 2,
        meaning: "Evidence body length is outside the schema.",
    },
    Registered {
        code: "ake.evidence.decoded_evidence_exceeds_4_mib",
        exit: 2,
        meaning: "Decoded evidence exceeds 4 MiB.",
    },
    Registered {
        code: "ake.capture.evidence_matches_credential_pattern_not_stored",
        exit: 2,
        meaning: "Evidence matches a credential pattern and was not stored.",
    },
    Registered {
        code: "ake.evidence.evidence_digest_does_not_match_body",
        exit: 2,
        meaning: "Evidence digest does not match the body.",
    },
    Registered {
        code: "ake.evidence.media_type_length_rejected",
        exit: 2,
        meaning: "Media type length is invalid.",
    },
    Registered {
        code: "ake.evidence.source_kind_not_recognized",
        exit: 2,
        meaning: "Source kind is not recognized.",
    },
    Registered {
        code: "ake.evidence.source_uri_length_rejected",
        exit: 2,
        meaning: "Source URI length is invalid.",
    },
    Registered {
        code: "ake.evidence.source_version_must_short_string_null",
        exit: 2,
        meaning: "source_version must be a short string or null.",
    },
    Registered {
        code: "ake.object.object_type_does_not_match_operation",
        exit: 2,
        meaning: "object_type does not match the operation.",
    },
    Registered {
        code: "ake.embedding.tokenizer_json_has_no_wordpiece_vocabulary",
        exit: 2,
        meaning: "tokenizer.json has no WordPiece vocabulary.",
    },
    Registered {
        code: "ake.embedding.tokenizer_json_has_token_id_out_range",
        exit: 2,
        meaning: "tokenizer.json has a token id out of range.",
    },
    Registered {
        code: "ake.embedding.tokenizer_json_has_no_unk_token",
        exit: 2,
        meaning: "tokenizer.json has no [UNK] token.",
    },
    Registered {
        code: "ake.embedding.embedding_model_does_not_fit_tokenizer_expected",
        exit: 1,
        meaning: "The embedding model does not fit its tokenizer: expected one int8 row and one scale per token.",
    },
    Registered {
        code: "ake.json.json_input_exceeds_8_mib",
        exit: 2,
        meaning: "JSON input exceeds 8 MiB.",
    },
    Registered {
        code: "ake.json.json_must_not_start_bom",
        exit: 2,
        meaning: "JSON must not start with a BOM.",
    },
    Registered {
        code: "ake.json.json_must_valid_utf_8",
        exit: 2,
        meaning: "JSON must be valid UTF-8.",
    },
    Registered {
        code: "ake.json.json_input_empty",
        exit: 2,
        meaning: "JSON input is empty.",
    },
    Registered {
        code: "ake.json.json_input_has_trailing_data",
        exit: 2,
        meaning: "JSON input has trailing data.",
    },
    Registered {
        code: "ake.json.json_exceeds_depth_64",
        exit: 2,
        meaning: "JSON exceeds depth 64.",
    },
    Registered {
        code: "ake.json.json_value_missing_rejected",
        exit: 2,
        meaning: "JSON value is missing or invalid.",
    },
    Registered {
        code: "ake.json.json_literal_rejected",
        exit: 2,
        meaning: "JSON literal is invalid.",
    },
    Registered {
        code: "ake.json.json_numbers_reject_leading_zeros",
        exit: 2,
        meaning: "JSON numbers reject leading zeros.",
    },
    Registered {
        code: "ake.json.json_number_rejected",
        exit: 2,
        meaning: "JSON number is invalid.",
    },
    Registered {
        code: "ake.json.only_finite_integers_accepted",
        exit: 2,
        meaning: "Only finite integers are accepted.",
    },
    Registered {
        code: "ake.json.json_integer_outside_i64",
        exit: 2,
        meaning: "JSON integer is outside i64.",
    },
    Registered {
        code: "ake.json.json_string_must_quoted",
        exit: 2,
        meaning: "JSON string must be quoted.",
    },
    Registered {
        code: "ake.json.json_string_unterminated",
        exit: 2,
        meaning: "JSON string is unterminated.",
    },
    Registered {
        code: "ake.json.json_string_contains_raw_control_character",
        exit: 2,
        meaning: "JSON string contains a raw control character.",
    },
    Registered {
        code: "ake.json.json_string_escape_rejected",
        exit: 2,
        meaning: "JSON string escape is invalid.",
    },
    Registered {
        code: "ake.json.json_surrogate_pair_incomplete",
        exit: 2,
        meaning: "JSON surrogate pair is incomplete.",
    },
    Registered {
        code: "ake.json.json_surrogate_pair_rejected",
        exit: 2,
        meaning: "JSON surrogate pair is invalid.",
    },
    Registered {
        code: "ake.json.json_unicode_escape_rejected",
        exit: 2,
        meaning: "JSON unicode escape is invalid.",
    },
    Registered {
        code: "ake.json.json_lone_surrogate_rejected",
        exit: 2,
        meaning: "JSON lone surrogate is invalid.",
    },
    Registered {
        code: "ake.json.json_unicode_escape_truncated",
        exit: 2,
        meaning: "JSON unicode escape is truncated.",
    },
    Registered {
        code: "ake.json.json_array_requires_commas",
        exit: 2,
        meaning: "JSON array requires commas.",
    },
    Registered {
        code: "ake.json.json_array_rejects_trailing_commas",
        exit: 2,
        meaning: "JSON array rejects trailing commas.",
    },
    Registered {
        code: "ake.json.json_object_requires_commas",
        exit: 2,
        meaning: "JSON object requires commas.",
    },
    Registered {
        code: "ake.json.json_object_rejects_trailing_commas",
        exit: 2,
        meaning: "JSON object rejects trailing commas.",
    },
    Registered {
        code: "ake.json.json_object_member_name_must_string",
        exit: 2,
        meaning: "JSON object member name must be a string.",
    },
    Registered {
        code: "ake.json.json_object_rejects_duplicate_members",
        exit: 2,
        meaning: "JSON object rejects duplicate members.",
    },
    Registered {
        code: "ake.json.json_object_member_requires_colon",
        exit: 2,
        meaning: "JSON object member requires a colon.",
    },
    Registered {
        code: "ake.broker.broker_accepted_owner_credential_ownership_not_c",
        exit: 3,
        meaning: "The broker accepted the owner credential. Ownership was not cleared.",
    },
    Registered {
        code: "ake.broker.broker_lock_identity_unreadable_ownership_not_cl",
        exit: 3,
        meaning: "Broker lock identity is unreadable. Ownership was not cleared.",
    },
    Registered {
        code: "ake.broker.broker_running_stop_before_operation",
        exit: 3,
        meaning: "The broker is running. Stop it before this operation.",
    },
    Registered {
        code: "ake.broker.broker_lock_identity_not_proven_ownership_not_cl",
        exit: 3,
        meaning: "Broker lock identity is not proven. Ownership was not cleared.",
    },
    Registered {
        code: "ake.broker.broker_endpoint_did_not_accept_authenticated_pro",
        exit: 3,
        meaning: "Broker endpoint did not accept an authenticated probe. Ownership was not cleared.",
    },
    Registered {
        code: "ake.broker.broker_endpoint_did_not_authenticate_owner_owner",
        exit: 3,
        meaning: "Broker endpoint did not authenticate the owner. Ownership was not cleared.",
    },
    Registered {
        code: "ake.broker.broker_did_not_accept_credential",
        exit: 6,
        meaning: "The broker did not accept the credential.",
    },
    Registered {
        code: "ake.broker.admission_full",
        exit: 6,
        meaning: "Admission is full.",
    },
    Registered {
        code: "ake.broker.frame_read_timeout",
        exit: 6,
        meaning: "The frame read deadline expired.",
    },
    Registered {
        code: "ake.broker.frame_write_timeout",
        exit: 6,
        meaning: "The frame write deadline expired.",
    },
    Registered {
        code: "ake.broker.unsupported_protocol_version",
        exit: 2,
        meaning: "Unsupported protocol version.",
    },
    Registered {
        code: "ake.broker.first_frame_must_authenticate",
        exit: 2,
        meaning: "The first frame must authenticate.",
    },
    Registered {
        code: "ake.broker.authentication_only_valid_as_first_frame",
        exit: 2,
        meaning: "Authentication is only valid as the first frame.",
    },
    Registered {
        code: "ake.broker.payload_must_object",
        exit: 2,
        meaning: "Payload must be an object.",
    },
    Registered {
        code: "ake.cli.give_exactly_one_file_path",
        exit: 2,
        meaning: "Give exactly one file path.",
    },
    Registered {
        code: "ake.cli.say_reason_who_named_deliverable_why_project_shi",
        exit: 2,
        meaning: "Say with --reason who named this deliverable or why the project ships it.",
    },
    Registered {
        code: "ake.credential.output_file_must_name_file",
        exit: 2,
        meaning: "output_file must name a file.",
    },
    Registered {
        code: "ake.credential.output_file_must_absolute",
        exit: 2,
        meaning: "output_file must be absolute.",
    },
    Registered {
        code: "ake.credential.output_file_must_valid_unicode",
        exit: 2,
        meaning: "output_file must be valid Unicode.",
    },
    Registered {
        code: "ake.credential.output_file_must_single_line",
        exit: 2,
        meaning: "output_file must be a single line.",
    },
    Registered {
        code: "ake.credential.credential_output_file_already_exists",
        exit: 3,
        meaning: "The credential output file already exists.",
    },
    Registered {
        code: "ake.credential.credential_output_file_reserved_pending_credenti",
        exit: 3,
        meaning: "The credential output file is reserved by a pending credential.",
    },
    Registered {
        code: "ake.credential.credential_file_exists_does_not_match_staged_tok",
        exit: 3,
        meaning: "The credential file exists and does not match the staged token.",
    },
    Registered {
        code: "ake.credential.published_credential_digest_does_not_match_stage",
        exit: 1,
        meaning: "Published credential digest does not match the stage.",
    },
    Registered {
        code: "ake.credential.credential_stage_version_not_supported",
        exit: 2,
        meaning: "Credential stage version is not supported.",
    },
    Registered {
        code: "ake.credential.credential_stage_incomplete",
        exit: 2,
        meaning: "Credential stage is incomplete.",
    },
    Registered {
        code: "ake.credential.staged_output_file_must_absolute",
        exit: 2,
        meaning: "Staged output_file must be absolute.",
    },
    Registered {
        code: "ake.credential.credential_stage_digest_does_not_match",
        exit: 1,
        meaning: "Credential stage digest does not match.",
    },
    Registered {
        code: "ake.storage.stored_row_shorter_than_layout",
        exit: 1,
        meaning: "A stored row is shorter than its layout.",
    },
    Registered {
        code: "ake.storage.expected_text_column",
        exit: 1,
        meaning: "Expected a text column.",
    },
    Registered {
        code: "ake.storage.expected_integer_column",
        exit: 1,
        meaning: "Expected an integer column.",
    },
    Registered {
        code: "ake.storage.key_column_null",
        exit: 1,
        meaning: "A key column is null.",
    },
    Registered {
        code: "ake.storage.stored_row_does_not_match_layout",
        exit: 1,
        meaning: "A stored row does not match its layout.",
    },
    Registered {
        code: "ake.storage.stored_key_has_broken_escape",
        exit: 1,
        meaning: "A stored key has a broken escape.",
    },
    Registered {
        code: "ake.storage.stored_key_not_valid_text",
        exit: 1,
        meaning: "A stored key is not valid text.",
    },
    Registered {
        code: "ake.storage.storage_operation_rejected",
        exit: 6,
        meaning: "Storage operation failed.",
    },
    Registered {
        code: "ake.storage.store_volume_lost",
        exit: 6,
        meaning: "The store volume is lost; the next call starts a new broker once it is back.",
    },
    Registered {
        code: "ake.storage.store_volume_lost_write_uncertain",
        exit: 6,
        meaning: "The store volume was lost during this write; it may still appear. Read the page before writing again.",
    },
    Registered {
        code: "ake.storage.stored_counter_malformed",
        exit: 1,
        meaning: "A stored counter is malformed.",
    },
    Registered {
        code: "ake.storage.unknown_index",
        exit: 1,
        meaning: "Unknown index.",
    },
    Registered {
        code: "ake.storage.posting_key_malformed",
        exit: 1,
        meaning: "A posting key is malformed.",
    },
    Registered {
        code: "ake.storage.edge_key_malformed",
        exit: 1,
        meaning: "An edge key is malformed.",
    },
    Registered {
        code: "ake.storage.catalog_key_malformed",
        exit: 1,
        meaning: "A catalog key is malformed.",
    },
    Registered {
        code: "ake.storage.vector_key_malformed",
        exit: 1,
        meaning: "A vector key is malformed.",
    },
    Registered {
        code: "ake.storage.write_conflicted_stored_state",
        exit: 3,
        meaning: "The write conflicted with stored state.",
    },
    Registered {
        code: "ake.store.store_already_exists",
        exit: 3,
        meaning: "The store already exists.",
    },
    Registered {
        code: "ake.store.stored_schema_version_not_supported_version",
        exit: 1,
        meaning: "Stored schema version is not the supported version.",
    },
    Registered {
        code: "ake.store.configured_store_does_not_exist_read_only_comman",
        exit: 2,
        meaning: "The configured store does not exist. Read-only commands do not create it.",
    },
    Registered {
        code: "ake.storage.store_writer_has_stopped",
        exit: 6,
        meaning: "The store writer has stopped.",
    },
    Registered {
        code: "ake.storage.writer_returned_unexpected_value",
        exit: 1,
        meaning: "The writer returned an unexpected value.",
    },
    Registered {
        code: "ake.storage.write_job_rejected_unexpectedly",
        exit: 1,
        meaning: "A write job failed unexpectedly.",
    },
    Registered {
        code: "ake.test.abandon",
        exit: 2,
        meaning: "abandon",
    },
    Registered {
        code: "ake.storage.request_deadline_elapsed_while_waiting_write",
        exit: 3,
        meaning: "The request deadline elapsed while waiting to write.",
    },
    Registered {
        code: "ake.time.timestamps_must_utc_whole_seconds",
        exit: 2,
        meaning: "Timestamps must be UTC whole seconds.",
    },
    Registered {
        code: "ake.time.timestamp_year_rejected",
        exit: 2,
        meaning: "Timestamp year is invalid.",
    },
    Registered {
        code: "ake.time.timestamp_month_rejected",
        exit: 2,
        meaning: "Timestamp month is invalid.",
    },
    Registered {
        code: "ake.time.timestamp_day_rejected",
        exit: 2,
        meaning: "Timestamp day is invalid.",
    },
    Registered {
        code: "ake.time.timestamp_hour_rejected",
        exit: 2,
        meaning: "Timestamp hour is invalid.",
    },
    Registered {
        code: "ake.time.timestamp_minute_rejected",
        exit: 2,
        meaning: "Timestamp minute is invalid.",
    },
    Registered {
        code: "ake.time.timestamp_second_rejected",
        exit: 2,
        meaning: "Timestamp second is invalid.",
    },
    Registered {
        code: "ake.time.timestamp_separators_rejected",
        exit: 2,
        meaning: "Timestamp separators are invalid.",
    },
    Registered {
        code: "ake.time.timestamp_fields_out_range",
        exit: 2,
        meaning: "Timestamp fields are out of range.",
    },
    Registered {
        code: "ake.time.timestamp_day_not_real_calendar_date",
        exit: 2,
        meaning: "Timestamp day is not a real calendar date.",
    },
    Registered {
        code: "ake.time.timestamp_arithmetic_left_supported_range",
        exit: 2,
        meaning: "Timestamp arithmetic left the supported range.",
    },
    Registered {
        code: "ake.space.space_must_string",
        exit: 2,
        meaning: "space must be a string.",
    },
    Registered {
        code: "ake.space.space_name_1_64_characters_z_0_9",
        exit: 2,
        meaning: "A space name is 1 to 64 characters of a-z, 0-9, '.', '_' or '-'.",
    },
    Registered {
        code: "ake.key.page_key_1_256_characters_no_whitespace",
        exit: 2,
        meaning: "A page key is 1 to 256 characters with no whitespace.",
    },
    Registered {
        code: "ake.remember.title_1_200_characters",
        exit: 2,
        meaning: "A title is 1 to 200 characters.",
    },
    Registered {
        code: "ake.remember.replace_old_text_new_text_old_text_not_empty",
        exit: 2,
        meaning: "replace is [old text, new text], and the old text is not empty.",
    },
    Registered {
        code: "ake.remember.give_body_replace_append_one_them",
        exit: 2,
        meaning: "Give the body, a replace or an append: one of them.",
    },
    Registered {
        code: "ake.remember.page_cannot_link_itself",
        exit: 2,
        meaning: "A page cannot link to itself.",
    },
    Registered {
        code: "ake.remember.source_must_non_empty_string",
        exit: 2,
        meaning: "source must be a non-empty string.",
    },
    Registered {
        code: "ake.remember.checked_says_how_page_checked_most_2048_characte",
        exit: 2,
        meaning: "checked says how the page was checked, in at most 2048 characters.",
    },
    Registered {
        code: "ake.remember.body_1_200000_characters",
        exit: 2,
        meaning: "A body is 1 to 200000 characters.",
    },
    Registered {
        code: "ake.forget.reason_required",
        exit: 2,
        meaning: "A reason is required.",
    },
    Registered {
        code: "ake.page.stored_page_malformed",
        exit: 1,
        meaning: "A stored page is malformed.",
    },
    Registered {
        code: "ake.get.give_1_32_page_keys",
        exit: 2,
        meaning: "Give 1 to 32 page keys.",
    },
    Registered {
        code: "ake.recall.hint_memory_unavailable",
        exit: 2,
        meaning: "The hint memory is unavailable.",
    },
    Registered {
        code: "ake.recall.give_1_8_queries",
        exit: 2,
        meaning: "Give 1 to 8 queries.",
    },
    Registered {
        code: "ake.recall.strategy_auto_topk_hint",
        exit: 2,
        meaning: "strategy is auto, topk or hint.",
    },
    Registered {
        code: "ake.policy.expected_policy_revision_must_integer",
        exit: 2,
        meaning: "expected_policy_revision must be an integer.",
    },
    Registered {
        code: "ake.policy.policy_revision_must_integer",
        exit: 2,
        meaning: "policy_revision must be an integer.",
    },
    Registered {
        code: "ake.policy.policy_revision_not_next_revision",
        exit: 3,
        meaning: "Policy revision is not the next revision.",
    },
    Registered {
        code: "ake.policy.namespace_epoch_policy_revision_changed",
        exit: 3,
        meaning: "Namespace epoch or policy revision changed.",
    },
    Registered {
        code: "ake.credential.namespace_id_must_identifier_null",
        exit: 2,
        meaning: "namespace_id must be an identifier or null.",
    },
    Registered {
        code: "ake.credential.actions_must_array",
        exit: 2,
        meaning: "actions must be an array.",
    },
    Registered {
        code: "ake.credential.credential_actions_outside_schema",
        exit: 2,
        meaning: "Credential actions are outside the schema.",
    },
    Registered {
        code: "ake.credential.action_must_string",
        exit: 2,
        meaning: "Action must be a string.",
    },
    Registered {
        code: "ake.credential.action_unknown_duplicated",
        exit: 2,
        meaning: "Action is unknown or duplicated.",
    },
    Registered {
        code: "ake.credential.credential_committed_but_file_not_published_yet",
        exit: 6,
        meaning: "The credential committed but its file is not published yet. Replay the same idempotency key or restart the broker.",
    },
    Registered {
        code: "ake.compile.compilation_plan_already_consumed",
        exit: 3,
        meaning: "The compilation plan was already consumed.",
    },
    Registered {
        code: "ake.compile.commit_batch_does_not_match_prepared_plan",
        exit: 3,
        meaning: "The commit batch does not match the prepared plan.",
    },
    Registered {
        code: "ake.compile.evidence_id_must_string",
        exit: 2,
        meaning: "Evidence id must be a string.",
    },
    Registered {
        code: "ake.compile.record_id_must_string",
        exit: 2,
        meaning: "Record id must be a string.",
    },
    Registered {
        code: "ake.commit.commit_batch_empty",
        exit: 2,
        meaning: "A commit batch is empty.",
    },
    Registered {
        code: "ake.commit.policy_revision_must_integer",
        exit: 2,
        meaning: "policy_revision must be an integer.",
    },
    Registered {
        code: "ake.commit.namespace_epoch_policy_revision_changed",
        exit: 3,
        meaning: "Namespace epoch or policy revision changed.",
    },
    Registered {
        code: "ake.identity.identifier_already_used_namespace",
        exit: 3,
        meaning: "Identifier is already used in this namespace.",
    },
    Registered {
        code: "ake.withdrawal.withdrawal_reason_required",
        exit: 2,
        meaning: "Withdrawal reason is required.",
    },
    Registered {
        code: "ake.withdrawal.evidence_cannot_withdrawn",
        exit: 3,
        meaning: "Evidence cannot be withdrawn.",
    },
    Registered {
        code: "ake.revision.revision_number_must_integer",
        exit: 2,
        meaning: "revision_number must be an integer.",
    },
    Registered {
        code: "ake.revision.parent_revision_id_rejected",
        exit: 2,
        meaning: "parent_revision_id is invalid.",
    },
    Registered {
        code: "ake.capture.revision_matches_credential_pattern_not_stored",
        exit: 2,
        meaning: "Revision matches a credential pattern and was not stored.",
    },
    Registered {
        code: "ake.revision.revision_digest_does_not_match_body",
        exit: 2,
        meaning: "Revision digest does not match the body.",
    },
    Registered {
        code: "ake.revision.new_record_requires_empty_head",
        exit: 3,
        meaning: "A new record requires an empty head.",
    },
    Registered {
        code: "ake.revision.record_head_does_not_exist",
        exit: 3,
        meaning: "The record head does not exist.",
    },
    Registered {
        code: "ake.revision.revision_does_not_extend_current_head",
        exit: 3,
        meaning: "Revision does not extend the current head.",
    },
    Registered {
        code: "ake.revision.record_key_already_owned",
        exit: 3,
        meaning: "The record key is already owned.",
    },
    Registered {
        code: "ake.revision.revision_cites_least_one_evidence_item",
        exit: 2,
        meaning: "A revision cites at least one evidence item.",
    },
    Registered {
        code: "ake.revision.citation_evidence_not_namespace",
        exit: 2,
        meaning: "Citation evidence is not in this namespace.",
    },
    Registered {
        code: "ake.revision.citation_digest_not_current_evidence",
        exit: 2,
        meaning: "Citation digest is not current evidence.",
    },
    Registered {
        code: "ake.revision.revision_classification_weaker_than_sources",
        exit: 2,
        meaning: "Revision classification is weaker than its sources.",
    },
    Registered {
        code: "ake.revision.parent_revision_missing",
        exit: 3,
        meaning: "Parent revision is missing.",
    },
    Registered {
        code: "ake.revision.revision_classification_weaker_than_parent",
        exit: 2,
        meaning: "Revision classification is weaker than its parent.",
    },
    Registered {
        code: "ake.revision.dependencies_must_array",
        exit: 2,
        meaning: "dependencies must be an array.",
    },
    Registered {
        code: "ake.revision.input_revisions_must_array",
        exit: 2,
        meaning: "input_revisions must be an array.",
    },
    Registered {
        code: "ake.revision.causal_dependency_graph_cyclic",
        exit: 2,
        meaning: "Causal dependency graph is cyclic.",
    },
    Registered {
        code: "ake.record.history_must_boolean",
        exit: 2,
        meaning: "history must be a boolean.",
    },
    Registered {
        code: "ake.record.historical_revision_access_requires_history_mode",
        exit: 2,
        meaning: "Historical revision access requires history mode.",
    },
    Registered {
        code: "ake.record.record_lookup_needs_key_record_id_revision_id",
        exit: 2,
        meaning: "Record lookup needs a key, record id, or revision id.",
    },
    Registered {
        code: "ake.query.generation_epoch_does_not_match_namespace",
        exit: 3,
        meaning: "Generation epoch does not match this namespace.",
    },
    Registered {
        code: "ake.query.query_strategy_not_recognized",
        exit: 2,
        meaning: "Query strategy is not recognized.",
    },
    Registered {
        code: "ake.revision.record_head_changed",
        exit: 3,
        meaning: "The record head changed.",
    },
    Registered {
        code: "ake.generalize.source_target_namespaces_must_differ",
        exit: 2,
        meaning: "Source and target namespaces must differ.",
    },
    Registered {
        code: "ake.generalize.sanitized_content_still_contains_source_identity",
        exit: 2,
        meaning: "Sanitized content still contains source identity.",
    },
    Registered {
        code: "ake.generalize.sanitized_content_still_contains_source_digest",
        exit: 2,
        meaning: "Sanitized content still contains a source digest.",
    },
    Registered {
        code: "ake.maintain.expire_days_1_3650",
        exit: 2,
        meaning: "expire_days is 1 to 3650.",
    },
    Registered {
        code: "ake.maintain.space_main_holds_knowledge_never_expired",
        exit: 2,
        meaning: "Space main holds knowledge and is never expired.",
    },
    Registered {
        code: "ake.maintain.repair_job_names_record_does_not_exist",
        exit: 1,
        meaning: "A repair job names a record that does not exist.",
    },
    Registered {
        code: "ake.export.destination_must_absolute",
        exit: 2,
        meaning: "destination must be absolute.",
    },
    Registered {
        code: "ake.import.import_input_not_knowledge_bundle",
        exit: 2,
        meaning: "Import input is not a knowledge bundle.",
    },
    Registered {
        code: "ake.import.import_destination_not_empty_namespace",
        exit: 3,
        meaning: "Import destination is not an empty namespace.",
    },
    Registered {
        code: "ake.backup.destination_must_absolute",
        exit: 2,
        meaning: "destination must be absolute.",
    },
    Registered {
        code: "ake.restore.backup_object_type_not_recognized",
        exit: 2,
        meaning: "Backup object type is not recognized.",
    },
    Registered {
        code: "ake.restore.backup_digest_does_not_match_content",
        exit: 1,
        meaning: "Backup digest does not match its content.",
    },
    Registered {
        code: "ake.restore.backup_credentials_missing",
        exit: 2,
        meaning: "Backup credentials are missing.",
    },
    Registered {
        code: "ake.restore.restore_target_already_contains_database",
        exit: 3,
        meaning: "Restore target already contains a database.",
    },
    Registered {
        code: "ake.migrate.source_version_must_integer",
        exit: 2,
        meaning: "source_version must be an integer.",
    },
    Registered {
        code: "ake.migrate.target_version_must_integer",
        exit: 2,
        meaning: "target_version must be an integer.",
    },
    Registered {
        code: "ake.migrate.only_schema_version_1_implemented",
        exit: 2,
        meaning: "Only schema version 1 is implemented.",
    },
    Registered {
        code: "ake.migrate.migration_backup_rejected_digest_check",
        exit: 1,
        meaning: "Migration backup failed its digest check.",
    },
    Registered {
        code: "ake.output.destination_already_exists",
        exit: 3,
        meaning: "The destination already exists.",
    },
    Registered {
        code: "ake.output.destination_names_no_file",
        exit: 2,
        meaning: "The destination names no file.",
    },
    Registered {
        code: "ake.commit.read_set_no_longer_current",
        exit: 3,
        meaning: "The read set is no longer current.",
    },
    Registered {
        code: "ake.commit.expected_head_rejected",
        exit: 2,
        meaning: "expected head is invalid.",
    },
    Registered {
        code: "ake.commit.expected_record_head_changed",
        exit: 3,
        meaning: "An expected record head changed.",
    },
    Registered {
        code: "ake.idempotency.idempotency_key_has_expired",
        exit: 3,
        meaning: "The idempotency key has expired.",
    },
    Registered {
        code: "ake.idempotency.idempotency_key_used_different_content",
        exit: 3,
        meaning: "The idempotency key was used with different content.",
    },
    Registered {
        code: "ake.policy.default_classification_cannot_public",
        exit: 2,
        meaning: "Default classification cannot be public.",
    },
    Registered {
        code: "ake.policy.grants_must_array_2",
        exit: 2,
        meaning: "grants must be an array.",
    },
    Registered {
        code: "ake.policy.actions_must_array",
        exit: 2,
        meaning: "actions must be an array.",
    },
    Registered {
        code: "ake.policy.grant_needs_least_one_action",
        exit: 2,
        meaning: "A grant needs at least one action.",
    },
    Registered {
        code: "ake.revision.revision_namespace_does_not_match_batch",
        exit: 2,
        meaning: "Revision namespace does not match the batch.",
    },
    Registered {
        code: "ake.revision.revision_kind_not_recognized",
        exit: 2,
        meaning: "Revision kind is not recognized.",
    },
    Registered {
        code: "ake.revision.revision_lifecycle_not_recognized",
        exit: 2,
        meaning: "Revision lifecycle is not recognized.",
    },
    Registered {
        code: "ake.revision.change_reason_required",
        exit: 2,
        meaning: "change_reason is required.",
    },
    Registered {
        code: "ake.revision.aliases_must_most_16_short_strings",
        exit: 2,
        meaning: "aliases must be at most 16 short strings.",
    },
    Registered {
        code: "ake.revision.compiled_must_boolean",
        exit: 2,
        meaning: "compiled must be a boolean.",
    },
    Registered {
        code: "ake.revision.compilation_does_not_match_compiled_flag",
        exit: 2,
        meaning: "compilation does not match the compiled flag.",
    },
    Registered {
        code: "ake.query.semantic_retrieval_not_enabled",
        exit: 3,
        meaning: "Semantic retrieval is not enabled.",
    },
    Registered {
        code: "ake.query.requested_generation_not_visible_yet",
        exit: 6,
        meaning: "The requested generation is not visible yet.",
    },
    Registered {
        code: "ake.query.result_cannot_fit_byte_budget",
        exit: 3,
        meaning: "The result cannot fit the byte budget.",
    },
    Registered {
        code: "ake.credential.operation_not_granted",
        exit: 4,
        meaning: "Operation is not granted.",
    },
    Registered {
        code: "ake.serve.operation_not_granted",
        exit: 4,
        meaning: "Operation is not granted.",
    },
    Registered {
        code: "ake.admin.operation_not_granted",
        exit: 4,
        meaning: "Operation is not granted.",
    },
    Registered {
        code: "ake.namespace.record_not_available",
        exit: 4,
        meaning: "Record is not available.",
    },
    Registered {
        code: "ake.namespace.operation_not_granted",
        exit: 4,
        meaning: "Operation is not granted.",
    },
    Registered {
        code: "ake.space.record_not_available",
        exit: 4,
        meaning: "Record is not available.",
    },
    Registered {
        code: "ake.page.record_not_available",
        exit: 4,
        meaning: "Record is not available.",
    },
    Registered {
        code: "ake.credential.record_not_available",
        exit: 4,
        meaning: "Record is not available.",
    },
    Registered {
        code: "ake.compile.record_not_available",
        exit: 4,
        meaning: "Record is not available.",
    },
    Registered {
        code: "ake.withdrawal.record_not_available",
        exit: 4,
        meaning: "Record is not available.",
    },
    Registered {
        code: "ake.record.operation_not_granted",
        exit: 4,
        meaning: "Operation is not granted.",
    },
    Registered {
        code: "ake.record.record_not_available",
        exit: 4,
        meaning: "Record is not available.",
    },
    Registered {
        code: "ake.revision.record_not_available",
        exit: 4,
        meaning: "Record is not available.",
    },
    Registered {
        code: "ake.generalize.operation_not_granted",
        exit: 4,
        meaning: "Operation is not granted.",
    },
    Registered {
        code: "ake.generalize.record_not_available",
        exit: 4,
        meaning: "Record is not available.",
    },
    Registered {
        code: "ake.restore.operation_not_granted",
        exit: 4,
        meaning: "Operation is not granted.",
    },
    Registered {
        code: "ake.cli.unknown_environment_variable",
        exit: 2,
        meaning: "An AKE_ environment variable is not recognized.",
    },
    Registered {
        code: "ake.cli.flag_unknown",
        exit: 2,
        meaning: "A flag is not recognized.",
    },
    Registered {
        code: "ake.cli.flag_missing_value",
        exit: 2,
        meaning: "A flag that takes a value was given none.",
    },
    Registered {
        code: "ake.cli.not_integer",
        exit: 2,
        meaning: "A numeric flag was not a whole number.",
    },
    Registered {
        code: "ake.cli.file_unreadable",
        exit: 2,
        meaning: "The --body-file path could not be read.",
    },
    Registered {
        code: "ake.config.out_of_range",
        exit: 2,
        meaning: "A configuration integer is outside its range.",
    },
    Registered {
        code: "ake.config.path_not_absolute",
        exit: 2,
        meaning: "A configuration path is not absolute.",
    },
    Registered {
        code: "ake.input.not_integer",
        exit: 2,
        meaning: "A field was not an integer.",
    },
    Registered {
        code: "ake.input.not_string_or_null",
        exit: 2,
        meaning: "A field was not a string or null.",
    },
    Registered {
        code: "ake.input.not_object_or_null",
        exit: 2,
        meaning: "A field was not an object or null.",
    },
    Registered {
        code: "ake.remember.relation_rejected",
        exit: 2,
        meaning: "A link relation is not one of the known relations.",
    },
    Registered {
        code: "ake.remember.link_missing",
        exit: 2,
        meaning: "A link names a page that is not in the space.",
    },
    Registered {
        code: "ake.remember.kind_rejected",
        exit: 2,
        meaning: "A page kind is not one of the known kinds.",
    },
    Registered {
        code: "ake.remember.status_too_long",
        exit: 2,
        meaning: "A status is one line of at most 120 characters.",
    },
    Registered {
        code: "ake.cli.status_operands",
        exit: 2,
        meaning: "Give a page key and its status, in quotes when it has spaces.",
    },
    Registered {
        code: "ake.section.heading_missing",
        exit: 2,
        meaning: "No heading of the page fits the section asked for. detail.text lists the headings.",
    },
    Registered {
        code: "ake.section.heading_repeated",
        exit: 2,
        meaning: "Several headings of the page fit the section asked for. detail.text lists them.",
    },
    Registered {
        code: "ake.remember.replace_missing",
        exit: 2,
        meaning: "The text to replace does not occur in the page.",
    },
    Registered {
        code: "ake.remember.replace_repeated",
        exit: 2,
        meaning: "The text to replace occurs more than once.",
    },
    Registered {
        code: "ake.remember.title_required",
        exit: 2,
        meaning: "A new page was given no title.",
    },
    Registered {
        code: "ake.remember.body_required",
        exit: 2,
        meaning: "A new page was given no whole body.",
    },
    Registered {
        code: "ake.storage.column_unknown",
        exit: 1,
        meaning: "A column name is not in the table.",
    },
    Registered {
        code: "ake.input.not_array",
        exit: 2,
        meaning: "A field was not an array.",
    },
    Registered {
        code: "ake.input.not_nonempty_strings",
        exit: 2,
        meaning: "An array holds a value that is not a non-empty string.",
    },
    Registered {
        code: "ake.input.field_missing",
        exit: 2,
        meaning: "A required field is absent.",
    },
    Registered {
        code: "ake.input.field_unknown",
        exit: 2,
        meaning: "A field is not in the contract.",
    },
    Registered {
        code: "ake.input.not_string",
        exit: 2,
        meaning: "A field was not a string.",
    },
    Registered {
        code: "ake.broker.process_inaccessible",
        exit: 3,
        meaning: "The broker lock names a process that cannot be inspected.",
    },
    Registered {
        code: "ake.broker.endpoint_inaccessible",
        exit: 3,
        meaning: "The broker endpoint could not be probed.",
    },
    Registered {
        code: "ake.broker.unreachable",
        exit: 6,
        meaning: "The local broker is not accepting connections.",
    },
    Registered {
        code: "ake.admin.not_granted",
        exit: 4,
        meaning: "Unclassified AccessDenied at admin; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.credential.not_granted",
        exit: 4,
        meaning: "Unclassified AccessDenied at credential; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.generalize.not_granted",
        exit: 4,
        meaning: "Unclassified AccessDenied at generalize; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.namespace.not_granted",
        exit: 4,
        meaning: "Unclassified AccessDenied at namespace; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.record.not_granted",
        exit: 4,
        meaning: "Unclassified AccessDenied at record; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.restore.not_granted",
        exit: 4,
        meaning: "Unclassified AccessDenied at restore; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.serve.not_granted",
        exit: 4,
        meaning: "Unclassified AccessDenied at serve; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.query.budget_exceeded",
        exit: 3,
        meaning: "Unclassified BudgetExceeded at query; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.storage.budget_exceeded",
        exit: 3,
        meaning: "Unclassified BudgetExceeded at storage; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.query.unavailable",
        exit: 3,
        meaning: "Unclassified CapabilityUnavailable at query; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.broker.state_refused",
        exit: 3,
        meaning: "Unclassified Conflict at broker; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.commit.state_refused",
        exit: 3,
        meaning: "Unclassified Conflict at commit; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.compile.state_refused",
        exit: 3,
        meaning: "Unclassified Conflict at compile; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.credential.state_refused",
        exit: 3,
        meaning: "Unclassified Conflict at credential; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.idempotency.state_refused",
        exit: 3,
        meaning: "Unclassified Conflict at idempotency; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.identity.state_refused",
        exit: 3,
        meaning: "Unclassified Conflict at identity; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.import.state_refused",
        exit: 3,
        meaning: "Unclassified Conflict at import; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.output.state_refused",
        exit: 3,
        meaning: "Unclassified Conflict at output; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.policy.state_refused",
        exit: 3,
        meaning: "Unclassified Conflict at policy; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.query.state_refused",
        exit: 3,
        meaning: "Unclassified Conflict at query; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.restore.state_refused",
        exit: 3,
        meaning: "Unclassified Conflict at restore; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.revision.state_refused",
        exit: 3,
        meaning: "Unclassified Conflict at revision; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.storage.state_refused",
        exit: 3,
        meaning: "Unclassified Conflict at storage; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.store.state_refused",
        exit: 3,
        meaning: "Unclassified Conflict at store; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.withdrawal.state_refused",
        exit: 3,
        meaning: "Unclassified Conflict at withdrawal; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.credential.data_corrupt",
        exit: 1,
        meaning: "Unclassified CorruptData at credential; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.embedding.data_corrupt",
        exit: 1,
        meaning: "Unclassified CorruptData at embedding; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.maintain.data_corrupt",
        exit: 1,
        meaning: "Unclassified CorruptData at maintain; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.migrate.data_corrupt",
        exit: 1,
        meaning: "Unclassified CorruptData at migrate; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.page.data_corrupt",
        exit: 1,
        meaning: "Unclassified CorruptData at page; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.restore.data_corrupt",
        exit: 1,
        meaning: "Unclassified CorruptData at restore; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.storage.data_corrupt",
        exit: 1,
        meaning: "Unclassified CorruptData at storage; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.store.data_corrupt",
        exit: 1,
        meaning: "Unclassified CorruptData at store; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.storage.invariant_broken",
        exit: 1,
        meaning: "Unclassified Internal at storage; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.backup.input_rejected",
        exit: 2,
        meaning: "Unclassified InvalidInput at backup; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.base64.input_rejected",
        exit: 2,
        meaning: "Unclassified InvalidInput at base64; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.broker.input_rejected",
        exit: 2,
        meaning: "Unclassified InvalidInput at broker; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.capture.input_rejected",
        exit: 2,
        meaning: "Unclassified InvalidInput at capture; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.classification.input_rejected",
        exit: 2,
        meaning: "Unclassified InvalidInput at classification; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.cli.input_rejected",
        exit: 2,
        meaning: "Unclassified InvalidInput at cli; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.commit.input_rejected",
        exit: 2,
        meaning: "Unclassified InvalidInput at commit; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.compile.input_rejected",
        exit: 2,
        meaning: "Unclassified InvalidInput at compile; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.config.input_rejected",
        exit: 2,
        meaning: "Unclassified InvalidInput at config; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.credential.input_rejected",
        exit: 2,
        meaning: "Unclassified InvalidInput at credential; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.embedding.input_rejected",
        exit: 2,
        meaning: "Unclassified InvalidInput at embedding; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.evidence.input_rejected",
        exit: 2,
        meaning: "Unclassified InvalidInput at evidence; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.export.input_rejected",
        exit: 2,
        meaning: "Unclassified InvalidInput at export; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.forget.input_rejected",
        exit: 2,
        meaning: "Unclassified InvalidInput at forget; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.generalize.input_rejected",
        exit: 2,
        meaning: "Unclassified InvalidInput at generalize; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.get.input_rejected",
        exit: 2,
        meaning: "Unclassified InvalidInput at get; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.hex.input_rejected",
        exit: 2,
        meaning: "Unclassified InvalidInput at hex; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.import.input_rejected",
        exit: 2,
        meaning: "Unclassified InvalidInput at import; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.input.input_rejected",
        exit: 2,
        meaning: "Unclassified InvalidInput at input; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.json.input_rejected",
        exit: 2,
        meaning: "Unclassified InvalidInput at json; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.key.input_rejected",
        exit: 2,
        meaning: "Unclassified InvalidInput at key; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.maintain.input_rejected",
        exit: 2,
        meaning: "Unclassified InvalidInput at maintain; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.migrate.input_rejected",
        exit: 2,
        meaning: "Unclassified InvalidInput at migrate; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.namespace.input_rejected",
        exit: 2,
        meaning: "Unclassified InvalidInput at namespace; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.object.input_rejected",
        exit: 2,
        meaning: "Unclassified InvalidInput at object; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.output.input_rejected",
        exit: 2,
        meaning: "Unclassified InvalidInput at output; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.policy.input_rejected",
        exit: 2,
        meaning: "Unclassified InvalidInput at policy; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.query.input_rejected",
        exit: 2,
        meaning: "Unclassified InvalidInput at query; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.recall.input_rejected",
        exit: 2,
        meaning: "Unclassified InvalidInput at recall; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.record.input_rejected",
        exit: 2,
        meaning: "Unclassified InvalidInput at record; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.remember.input_rejected",
        exit: 2,
        meaning: "Unclassified InvalidInput at remember; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.request.input_rejected",
        exit: 2,
        meaning: "Unclassified InvalidInput at request; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.restore.input_rejected",
        exit: 2,
        meaning: "Unclassified InvalidInput at restore; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.revision.input_rejected",
        exit: 2,
        meaning: "Unclassified InvalidInput at revision; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.space.input_rejected",
        exit: 2,
        meaning: "Unclassified InvalidInput at space; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.store.input_rejected",
        exit: 2,
        meaning: "Unclassified InvalidInput at store; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.test.input_rejected",
        exit: 2,
        meaning: "Unclassified InvalidInput at test; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.time.input_rejected",
        exit: 2,
        meaning: "Unclassified InvalidInput at time; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.withdrawal.input_rejected",
        exit: 2,
        meaning: "Unclassified InvalidInput at withdrawal; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.compile.missing",
        exit: 4,
        meaning: "Unclassified NotFound at compile; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.credential.missing",
        exit: 4,
        meaning: "Unclassified NotFound at credential; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.generalize.missing",
        exit: 4,
        meaning: "Unclassified NotFound at generalize; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.namespace.missing",
        exit: 4,
        meaning: "Unclassified NotFound at namespace; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.page.missing",
        exit: 4,
        meaning: "Unclassified NotFound at page; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.record.missing",
        exit: 4,
        meaning: "Unclassified NotFound at record; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.revision.missing",
        exit: 4,
        meaning: "Unclassified NotFound at revision; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.space.missing",
        exit: 4,
        meaning: "Unclassified NotFound at space; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.withdrawal.missing",
        exit: 4,
        meaning: "Unclassified NotFound at withdrawal; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.broker.os_rejected",
        exit: 6,
        meaning: "Unclassified Unavailable at broker; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.credential.os_rejected",
        exit: 6,
        meaning: "Unclassified Unavailable at credential; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.query.os_rejected",
        exit: 6,
        meaning: "Unclassified Unavailable at query; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.random.os_rejected",
        exit: 6,
        meaning: "Unclassified Unavailable at random; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.storage.os_rejected",
        exit: 6,
        meaning: "Unclassified Unavailable at storage; detail.text holds the observed text.",
    },
    Registered {
        code: "ake.internal.input_rejected",
        exit: 2,
        meaning: "Unclassified usage with no registered stage.",
    },
    Registered {
        code: "ake.internal.not_granted",
        exit: 4,
        meaning: "Unclassified denial with no registered stage.",
    },
    Registered {
        code: "ake.internal.missing",
        exit: 4,
        meaning: "Unclassified absence with no registered stage.",
    },
    Registered {
        code: "ake.internal.state_refused",
        exit: 3,
        meaning: "Unclassified refusal with no registered stage.",
    },
    Registered {
        code: "ake.internal.os_rejected",
        exit: 6,
        meaning: "Unclassified unavailable failure with no registered stage.",
    },
    Registered {
        code: "ake.internal.data_corrupt",
        exit: 1,
        meaning: "Unclassified corrupt data with no registered stage.",
    },
    Registered {
        code: "ake.internal.unavailable",
        exit: 3,
        meaning: "Unclassified capability refusal with no registered stage.",
    },
    Registered {
        code: "ake.internal.budget_exceeded",
        exit: 3,
        meaning: "Unclassified budget refusal with no registered stage.",
    },
    Registered {
        code: "ake.internal.invariant_broken",
        exit: 1,
        meaning: "Unclassified internal failure with no registered stage.",
    },
    Registered {
        code: "ake.trace.replaced",
        exit: 2,
        meaning: "A trace id was missing or malformed and was replaced. Logged, not a failed call.",
    },
    Registered {
        code: "ake.os.call_rejected",
        exit: 6,
        meaning: "The operating system rejected a call. detail.text is the OS text.",
    },
    Registered {
        code: "ake.output.cleanup_failed",
        exit: 1,
        meaning: "The operation failed and a following cleanup also failed.",
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_match_the_registry_rule() {
        let pattern = regex_lite();
        let mut seen = std::collections::HashSet::new();
        for item in ALL {
            assert!(pattern(item.code), "{}", item.code);
            assert!(seen.insert(item.code), "duplicate {}", item.code);
            assert!((0..=6).contains(&item.exit), "{}", item.code);
            assert!(!item.meaning.is_empty(), "{}", item.code);
            let reason = item.code.rsplit('.').next().unwrap_or("");
            assert!(
                reason != "error" && reason != "failed" && reason != "invalid",
                "{}",
                item.code
            );
        }
    }

    fn regex_lite() -> impl Fn(&str) -> bool {
        |code: &str| {
            let parts: Vec<&str> = code.split('.').collect();
            if parts.len() < 3 || parts.len() > 4 || parts[0] != "ake" {
                return false;
            }
            parts.iter().all(|part| {
                let mut chars = part.chars();
                match chars.next() {
                    Some(first) if first.is_ascii_lowercase() => {}
                    _ => return false,
                }
                chars.all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '_')
            })
        }
    }
}
