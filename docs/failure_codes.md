# Response codes

Registry of `ake` failure codes. The exit code is the class from the response contract.

| code | exit | meaning |
| --- | --- | --- |
| `ake.broker.connection_denied` | 4 | The broker connection was denied. |
| `ake.cli.read_only_command_required` | 2 | --read-only requires recall, get, index or resume. |
| `ake.cli.read_only_config_override` | 2 | --read-only uses the installed configuration. |
| `ake.config.installed_config_required` | 2 | --read-only needs the configuration beside ake. |
| `ake.cli.give_body_file_not_both` | 2 | Give --body or --body-file, not both. |
| `ake.cli.give_exactly_one_page_key` | 2 | Give exactly one page key. |
| `ake.cli.say_what_task_question` | 2 | Say what the task or question is. |
| `ake.cli.give_least_one_page_key` | 2 | Give at least one page key. |
| `ake.cli.give_most_one_key_prefix` | 2 | Give at most one key prefix. |
| `ake.cli.no_aliases_no_links_take_place_alias_link` | 2 | --no-aliases and --no-links take the place of --alias and --link. |
| `ake.cli.link_takes_relation_key` | 2 | --link takes <relation>:<key>. |
| `ake.broker.start_failed` | 6 | The broker did not start. Run `ake broker diagnose`, and `ake store init` on a new machine. |
| `ake.store.data_root_not_empty` | 3 | The data root is not empty. |
| `ake.credential.credential_file_already_exists` | 3 | The credential file already exists. |
| `ake.store.data_root_holds_database_never_initialized_remov` | 3 | The data root holds a database that was never initialized. Remove the data root and run store init again. |
| `ake.credential.recovered_credential_not_owner_credential` | 3 | The recovered credential is not an owner credential. |
| `ake.credential.stored_credential_digest_does_not_match_stage` | 1 | Stored credential digest does not match the stage. |
| `ake.credential.stored_actions_rejected` | 1 | Stored actions are invalid. |
| `ake.credential.stored_action_rejected` | 1 | Stored action is invalid. |
| `ake.credential.stored_action_not_contract` | 1 | Stored action is not in the contract. |
| `ake.credential.credential_scope_rejected` | 1 | Credential scope is invalid. |
| `ake.request.operation_not_recognized` | 2 | Operation is not recognized. |
| `ake.policy.grants_must_array` | 2 | Grants must be an array. |
| `ake.namespace.namespace_does_not_match_payload_namespace_id` | 2 | --namespace-id does not match the payload namespace_id. |
| `ake.config.missing` | 2 | No configuration: pass --config, set AKE_CONFIG_PATH, or install with tools/install.py. |
| `ake.input.input_path_must_absolute` | 2 | --payload-file path must be absolute or '-'. |
| `ake.restore.backup_path_must_absolute` | 2 | backup_path must be absolute. |
| `ake.cli.command_not_recognized` | 2 | Command is not recognized. |
| `ake.config.configuration_path_must_absolute` | 2 | Configuration path must be absolute. |
| `ake.config.unsupported_configuration_schema` | 2 | Unsupported configuration schema. |
| `ake.config.endpoint_must_local_named_pipe_absolute_unix_soc` | 2 | Endpoint must be a local named pipe or an absolute unix socket. |
| `ake.config.semantic_enabled_must_boolean` | 2 | semantic_enabled must be a boolean. |
| `ake.config.semantic_enabled_needs_embedding_model_path_embe` | 2 | semantic_enabled needs embedding_model, the path of the embedding table. |
| `ake.config.command_must_non_empty_string` | 2 | command must be a non-empty string. |
| `ake.config.configuration_file_could_not_read` | 2 | Configuration file could not be read. |
| `ake.hex.expected_lowercase_uppercase_hexadecimal` | 2 | Expected lowercase or uppercase hexadecimal. |
| `ake.credential.credential_token_must_256_bits` | 2 | Credential token must be 256 bits. |
| `ake.base64.base64_input_must_padded_groups_four` | 2 | Base64 input must be padded groups of four. |
| `ake.base64.base64_input_contains_non_alphabet_byte` | 2 | Base64 input contains a non-alphabet byte. |
| `ake.base64.base64_padding_misplaced` | 2 | Base64 padding is misplaced. |
| `ake.base64.base64_padding_must_terminal` | 2 | Base64 padding must be terminal. |
| `ake.evidence.encoding_must_utf8_base64` | 2 | Encoding must be utf8 or base64. |
| `ake.random.operating_system_random_source_rejected` | 6 | Operating system random source failed. |
| `ake.classification.classification_not_recognized` | 2 | Classification is not recognized. |
| `ake.evidence.evidence_namespace_does_not_match_operation` | 2 | Evidence namespace does not match the operation. |
| `ake.evidence.evidence_body_length_outside_schema` | 2 | Evidence body length is outside the schema. |
| `ake.evidence.decoded_evidence_exceeds_4_mib` | 2 | Decoded evidence exceeds 4 MiB. |
| `ake.capture.evidence_matches_credential_pattern_not_stored` | 2 | Evidence matches a credential pattern and was not stored. |
| `ake.evidence.evidence_digest_does_not_match_body` | 2 | Evidence digest does not match the body. |
| `ake.evidence.media_type_length_rejected` | 2 | Media type length is invalid. |
| `ake.evidence.source_kind_not_recognized` | 2 | Source kind is not recognized. |
| `ake.evidence.source_uri_length_rejected` | 2 | Source URI length is invalid. |
| `ake.evidence.source_version_must_short_string_null` | 2 | source_version must be a short string or null. |
| `ake.object.object_type_does_not_match_operation` | 2 | object_type does not match the operation. |
| `ake.embedding.tokenizer_json_has_no_wordpiece_vocabulary` | 2 | tokenizer.json has no WordPiece vocabulary. |
| `ake.embedding.tokenizer_json_has_token_id_out_range` | 2 | tokenizer.json has a token id out of range. |
| `ake.embedding.tokenizer_json_has_no_unk_token` | 2 | tokenizer.json has no [UNK] token. |
| `ake.embedding.embedding_model_does_not_fit_tokenizer_expected` | 1 | The embedding model does not fit its tokenizer: expected one int8 row and one scale per token. |
| `ake.json.json_input_exceeds_8_mib` | 2 | JSON input exceeds 8 MiB. |
| `ake.json.json_must_not_start_bom` | 2 | JSON must not start with a BOM. |
| `ake.json.json_must_valid_utf_8` | 2 | JSON must be valid UTF-8. |
| `ake.json.json_input_empty` | 2 | JSON input is empty. |
| `ake.json.json_input_has_trailing_data` | 2 | JSON input has trailing data. |
| `ake.json.json_exceeds_depth_64` | 2 | JSON exceeds depth 64. |
| `ake.json.json_value_missing_rejected` | 2 | JSON value is missing or invalid. |
| `ake.json.json_literal_rejected` | 2 | JSON literal is invalid. |
| `ake.json.json_numbers_reject_leading_zeros` | 2 | JSON numbers reject leading zeros. |
| `ake.json.json_number_rejected` | 2 | JSON number is invalid. |
| `ake.json.only_finite_integers_accepted` | 2 | Only finite integers are accepted. |
| `ake.json.json_integer_outside_i64` | 2 | JSON integer is outside i64. |
| `ake.json.json_string_must_quoted` | 2 | JSON string must be quoted. |
| `ake.json.json_string_unterminated` | 2 | JSON string is unterminated. |
| `ake.json.json_string_contains_raw_control_character` | 2 | JSON string contains a raw control character. |
| `ake.json.json_string_escape_rejected` | 2 | JSON string escape is invalid. |
| `ake.json.json_surrogate_pair_incomplete` | 2 | JSON surrogate pair is incomplete. |
| `ake.json.json_surrogate_pair_rejected` | 2 | JSON surrogate pair is invalid. |
| `ake.json.json_unicode_escape_rejected` | 2 | JSON unicode escape is invalid. |
| `ake.json.json_lone_surrogate_rejected` | 2 | JSON lone surrogate is invalid. |
| `ake.json.json_unicode_escape_truncated` | 2 | JSON unicode escape is truncated. |
| `ake.json.json_array_requires_commas` | 2 | JSON array requires commas. |
| `ake.json.json_array_rejects_trailing_commas` | 2 | JSON array rejects trailing commas. |
| `ake.json.json_object_requires_commas` | 2 | JSON object requires commas. |
| `ake.json.json_object_rejects_trailing_commas` | 2 | JSON object rejects trailing commas. |
| `ake.json.json_object_member_name_must_string` | 2 | JSON object member name must be a string. |
| `ake.json.json_object_rejects_duplicate_members` | 2 | JSON object rejects duplicate members. |
| `ake.json.json_object_member_requires_colon` | 2 | JSON object member requires a colon. |
| `ake.broker.broker_accepted_owner_credential_ownership_not_c` | 3 | The broker accepted the owner credential. Ownership was not cleared. |
| `ake.broker.broker_lock_identity_unreadable_ownership_not_cl` | 3 | Broker lock identity is unreadable. Ownership was not cleared. |
| `ake.broker.broker_running_stop_before_operation` | 3 | The broker is running. Stop it before this operation. |
| `ake.broker.broker_lock_identity_not_proven_ownership_not_cl` | 3 | Broker lock identity is not proven. Ownership was not cleared. |
| `ake.broker.broker_endpoint_did_not_accept_authenticated_pro` | 3 | Broker endpoint did not accept an authenticated probe. Ownership was not cleared. |
| `ake.broker.broker_endpoint_did_not_authenticate_owner_owner` | 3 | Broker endpoint did not authenticate the owner. Ownership was not cleared. |
| `ake.broker.broker_did_not_accept_credential` | 6 | The broker did not accept the credential. |
| `ake.broker.admission_full` | 6 | Admission is full. |
| `ake.broker.frame_read_timeout` | 6 | The frame read deadline expired. |
| `ake.broker.frame_write_timeout` | 6 | The frame write deadline expired. |
| `ake.broker.unsupported_protocol_version` | 2 | Unsupported protocol version. |
| `ake.broker.first_frame_must_authenticate` | 2 | The first frame must authenticate. |
| `ake.broker.authentication_only_valid_as_first_frame` | 2 | Authentication is only valid as the first frame. |
| `ake.broker.payload_must_object` | 2 | Payload must be an object. |
| `ake.cli.give_exactly_one_file_path` | 2 | Give exactly one file path. |
| `ake.cli.say_reason_who_named_deliverable_why_project_shi` | 2 | Say with --reason who named this deliverable or why the project ships it. |
| `ake.credential.output_file_must_name_file` | 2 | output_file must name a file. |
| `ake.credential.output_file_must_absolute` | 2 | output_file must be absolute. |
| `ake.credential.output_file_must_valid_unicode` | 2 | output_file must be valid Unicode. |
| `ake.credential.output_file_must_single_line` | 2 | output_file must be a single line. |
| `ake.credential.credential_output_file_already_exists` | 3 | The credential output file already exists. |
| `ake.credential.credential_output_file_reserved_pending_credenti` | 3 | The credential output file is reserved by a pending credential. |
| `ake.credential.credential_file_exists_does_not_match_staged_tok` | 3 | The credential file exists and does not match the staged token. |
| `ake.credential.published_credential_digest_does_not_match_stage` | 1 | Published credential digest does not match the stage. |
| `ake.credential.credential_stage_version_not_supported` | 2 | Credential stage version is not supported. |
| `ake.credential.credential_stage_incomplete` | 2 | Credential stage is incomplete. |
| `ake.credential.staged_output_file_must_absolute` | 2 | Staged output_file must be absolute. |
| `ake.credential.credential_stage_digest_does_not_match` | 1 | Credential stage digest does not match. |
| `ake.storage.stored_row_shorter_than_layout` | 1 | A stored row is shorter than its layout. |
| `ake.storage.expected_text_column` | 1 | Expected a text column. |
| `ake.storage.expected_integer_column` | 1 | Expected an integer column. |
| `ake.storage.key_column_null` | 1 | A key column is null. |
| `ake.storage.stored_row_does_not_match_layout` | 1 | A stored row does not match its layout. |
| `ake.storage.stored_key_has_broken_escape` | 1 | A stored key has a broken escape. |
| `ake.storage.stored_key_not_valid_text` | 1 | A stored key is not valid text. |
| `ake.storage.storage_operation_rejected` | 6 | Storage operation failed. |
| `ake.storage.store_volume_lost` | 6 | The store volume is lost; the next call starts a new broker once it is back. |
| `ake.storage.store_volume_lost_write_uncertain` | 6 | The store volume was lost during this write; it may still appear. Read the page before writing again. |
| `ake.storage.stored_counter_malformed` | 1 | A stored counter is malformed. |
| `ake.storage.unknown_index` | 1 | Unknown index. |
| `ake.storage.posting_key_malformed` | 1 | A posting key is malformed. |
| `ake.storage.edge_key_malformed` | 1 | An edge key is malformed. |
| `ake.storage.catalog_key_malformed` | 1 | A catalog key is malformed. |
| `ake.storage.vector_key_malformed` | 1 | A vector key is malformed. |
| `ake.storage.write_conflicted_stored_state` | 3 | The write conflicted with stored state. |
| `ake.store.store_already_exists` | 3 | The store already exists. |
| `ake.store.stored_schema_version_not_supported_version` | 1 | Stored schema version is not the supported version. |
| `ake.store.configured_store_does_not_exist_read_only_comman` | 2 | The configured store does not exist. Read-only commands do not create it. |
| `ake.storage.store_writer_has_stopped` | 6 | The store writer has stopped. |
| `ake.storage.writer_returned_unexpected_value` | 1 | The writer returned an unexpected value. |
| `ake.storage.write_job_rejected_unexpectedly` | 1 | A write job failed unexpectedly. |
| `ake.test.abandon` | 2 | abandon |
| `ake.storage.request_deadline_elapsed_while_waiting_write` | 3 | The request deadline elapsed while waiting to write. |
| `ake.time.timestamps_must_utc_whole_seconds` | 2 | Timestamps must be UTC whole seconds. |
| `ake.time.timestamp_year_rejected` | 2 | Timestamp year is invalid. |
| `ake.time.timestamp_month_rejected` | 2 | Timestamp month is invalid. |
| `ake.time.timestamp_day_rejected` | 2 | Timestamp day is invalid. |
| `ake.time.timestamp_hour_rejected` | 2 | Timestamp hour is invalid. |
| `ake.time.timestamp_minute_rejected` | 2 | Timestamp minute is invalid. |
| `ake.time.timestamp_second_rejected` | 2 | Timestamp second is invalid. |
| `ake.time.timestamp_separators_rejected` | 2 | Timestamp separators are invalid. |
| `ake.time.timestamp_fields_out_range` | 2 | Timestamp fields are out of range. |
| `ake.time.timestamp_day_not_real_calendar_date` | 2 | Timestamp day is not a real calendar date. |
| `ake.time.timestamp_arithmetic_left_supported_range` | 2 | Timestamp arithmetic left the supported range. |
| `ake.space.space_must_string` | 2 | space must be a string. |
| `ake.space.space_name_1_64_characters_z_0_9` | 2 | A space name is 1 to 64 characters of a-z, 0-9, '.', '_' or '-'. |
| `ake.key.page_key_1_256_characters_no_whitespace` | 2 | A page key is 1 to 256 characters with no whitespace. |
| `ake.remember.title_1_200_characters` | 2 | A title is 1 to 200 characters. |
| `ake.remember.replace_old_text_new_text_old_text_not_empty` | 2 | replace is [old text, new text], and the old text is not empty. |
| `ake.remember.give_body_replace_append_one_them` | 2 | Give the body, a replace or an append: one of them. |
| `ake.remember.page_cannot_link_itself` | 2 | A page cannot link to itself. |
| `ake.remember.source_must_non_empty_string` | 2 | source must be a non-empty string. |
| `ake.remember.checked_says_how_page_checked_most_2048_characte` | 2 | checked says how the page was checked, in at most 2048 characters. |
| `ake.remember.body_1_200000_characters` | 2 | A body is 1 to 200000 characters. |
| `ake.forget.reason_required` | 2 | A reason is required. |
| `ake.page.stored_page_malformed` | 1 | A stored page is malformed. |
| `ake.get.give_1_32_page_keys` | 2 | Give 1 to 32 page keys. |
| `ake.recall.hint_memory_unavailable` | 2 | The hint memory is unavailable. |
| `ake.recall.give_1_8_queries` | 2 | Give 1 to 8 queries. |
| `ake.recall.strategy_auto_topk_hint` | 2 | strategy is auto, topk or hint. |
| `ake.policy.expected_policy_revision_must_integer` | 2 | expected_policy_revision must be an integer. |
| `ake.policy.policy_revision_must_integer` | 2 | policy_revision must be an integer. |
| `ake.policy.policy_revision_not_next_revision` | 3 | Policy revision is not the next revision. |
| `ake.policy.namespace_epoch_policy_revision_changed` | 3 | Namespace epoch or policy revision changed. |
| `ake.credential.namespace_id_must_identifier_null` | 2 | namespace_id must be an identifier or null. |
| `ake.credential.actions_must_array` | 2 | actions must be an array. |
| `ake.credential.credential_actions_outside_schema` | 2 | Credential actions are outside the schema. |
| `ake.credential.action_must_string` | 2 | Action must be a string. |
| `ake.credential.action_unknown_duplicated` | 2 | Action is unknown or duplicated. |
| `ake.credential.credential_committed_but_file_not_published_yet` | 6 | The credential committed but its file is not published yet. Replay the same idempotency key or restart the broker. |
| `ake.compile.compilation_plan_already_consumed` | 3 | The compilation plan was already consumed. |
| `ake.compile.commit_batch_does_not_match_prepared_plan` | 3 | The commit batch does not match the prepared plan. |
| `ake.compile.evidence_id_must_string` | 2 | Evidence id must be a string. |
| `ake.compile.record_id_must_string` | 2 | Record id must be a string. |
| `ake.commit.commit_batch_empty` | 2 | A commit batch is empty. |
| `ake.commit.policy_revision_must_integer` | 2 | policy_revision must be an integer. |
| `ake.commit.namespace_epoch_policy_revision_changed` | 3 | Namespace epoch or policy revision changed. |
| `ake.identity.identifier_already_used_namespace` | 3 | Identifier is already used in this namespace. |
| `ake.withdrawal.withdrawal_reason_required` | 2 | Withdrawal reason is required. |
| `ake.withdrawal.evidence_cannot_withdrawn` | 3 | Evidence cannot be withdrawn. |
| `ake.revision.revision_number_must_integer` | 2 | revision_number must be an integer. |
| `ake.revision.parent_revision_id_rejected` | 2 | parent_revision_id is invalid. |
| `ake.capture.revision_matches_credential_pattern_not_stored` | 2 | Revision matches a credential pattern and was not stored. |
| `ake.revision.revision_digest_does_not_match_body` | 2 | Revision digest does not match the body. |
| `ake.revision.new_record_requires_empty_head` | 3 | A new record requires an empty head. |
| `ake.revision.record_head_does_not_exist` | 3 | The record head does not exist. |
| `ake.revision.revision_does_not_extend_current_head` | 3 | Revision does not extend the current head. |
| `ake.revision.record_key_already_owned` | 3 | The record key is already owned. |
| `ake.revision.revision_cites_least_one_evidence_item` | 2 | A revision cites at least one evidence item. |
| `ake.revision.citation_evidence_not_namespace` | 2 | Citation evidence is not in this namespace. |
| `ake.revision.citation_digest_not_current_evidence` | 2 | Citation digest is not current evidence. |
| `ake.revision.revision_classification_weaker_than_sources` | 2 | Revision classification is weaker than its sources. |
| `ake.revision.parent_revision_missing` | 3 | Parent revision is missing. |
| `ake.revision.revision_classification_weaker_than_parent` | 2 | Revision classification is weaker than its parent. |
| `ake.revision.dependencies_must_array` | 2 | dependencies must be an array. |
| `ake.revision.input_revisions_must_array` | 2 | input_revisions must be an array. |
| `ake.revision.causal_dependency_graph_cyclic` | 2 | Causal dependency graph is cyclic. |
| `ake.record.history_must_boolean` | 2 | history must be a boolean. |
| `ake.record.historical_revision_access_requires_history_mode` | 2 | Historical revision access requires history mode. |
| `ake.record.record_lookup_needs_key_record_id_revision_id` | 2 | Record lookup needs a key, record id, or revision id. |
| `ake.query.generation_epoch_does_not_match_namespace` | 3 | Generation epoch does not match this namespace. |
| `ake.query.query_strategy_not_recognized` | 2 | Query strategy is not recognized. |
| `ake.revision.record_head_changed` | 3 | The record head changed. |
| `ake.generalize.source_target_namespaces_must_differ` | 2 | Source and target namespaces must differ. |
| `ake.generalize.sanitized_content_still_contains_source_identity` | 2 | Sanitized content still contains source identity. |
| `ake.generalize.sanitized_content_still_contains_source_digest` | 2 | Sanitized content still contains a source digest. |
| `ake.maintain.expire_days_1_3650` | 2 | expire_days is 1 to 3650. |
| `ake.maintain.space_main_holds_knowledge_never_expired` | 2 | Space main holds knowledge and is never expired. |
| `ake.maintain.repair_job_names_record_does_not_exist` | 1 | A repair job names a record that does not exist. |
| `ake.export.destination_must_absolute` | 2 | destination must be absolute. |
| `ake.import.import_input_not_knowledge_bundle` | 2 | Import input is not a knowledge bundle. |
| `ake.import.import_destination_not_empty_namespace` | 3 | Import destination is not an empty namespace. |
| `ake.backup.destination_must_absolute` | 2 | destination must be absolute. |
| `ake.restore.backup_object_type_not_recognized` | 2 | Backup object type is not recognized. |
| `ake.restore.backup_digest_does_not_match_content` | 1 | Backup digest does not match its content. |
| `ake.restore.backup_credentials_missing` | 2 | Backup credentials are missing. |
| `ake.restore.restore_target_already_contains_database` | 3 | Restore target already contains a database. |
| `ake.migrate.source_version_must_integer` | 2 | source_version must be an integer. |
| `ake.migrate.target_version_must_integer` | 2 | target_version must be an integer. |
| `ake.migrate.only_schema_version_1_implemented` | 2 | Only schema version 1 is implemented. |
| `ake.migrate.migration_backup_rejected_digest_check` | 1 | Migration backup failed its digest check. |
| `ake.output.destination_already_exists` | 3 | The destination already exists. |
| `ake.output.destination_names_no_file` | 2 | The destination names no file. |
| `ake.commit.read_set_no_longer_current` | 3 | The read set is no longer current. |
| `ake.commit.expected_head_rejected` | 2 | expected head is invalid. |
| `ake.commit.expected_record_head_changed` | 3 | An expected record head changed. |
| `ake.idempotency.idempotency_key_has_expired` | 3 | The idempotency key has expired. |
| `ake.idempotency.idempotency_key_used_different_content` | 3 | The idempotency key was used with different content. |
| `ake.policy.default_classification_cannot_public` | 2 | Default classification cannot be public. |
| `ake.policy.grants_must_array_2` | 2 | grants must be an array. |
| `ake.policy.actions_must_array` | 2 | actions must be an array. |
| `ake.policy.grant_needs_least_one_action` | 2 | A grant needs at least one action. |
| `ake.revision.revision_namespace_does_not_match_batch` | 2 | Revision namespace does not match the batch. |
| `ake.revision.revision_kind_not_recognized` | 2 | Revision kind is not recognized. |
| `ake.revision.revision_lifecycle_not_recognized` | 2 | Revision lifecycle is not recognized. |
| `ake.revision.change_reason_required` | 2 | change_reason is required. |
| `ake.revision.aliases_must_most_16_short_strings` | 2 | aliases must be at most 16 short strings. |
| `ake.revision.compiled_must_boolean` | 2 | compiled must be a boolean. |
| `ake.revision.compilation_does_not_match_compiled_flag` | 2 | compilation does not match the compiled flag. |
| `ake.query.semantic_retrieval_not_enabled` | 3 | Semantic retrieval is not enabled. |
| `ake.query.requested_generation_not_visible_yet` | 6 | The requested generation is not visible yet. |
| `ake.query.result_cannot_fit_byte_budget` | 3 | The result cannot fit the byte budget. |
| `ake.credential.operation_not_granted` | 4 | Operation is not granted. |
| `ake.serve.operation_not_granted` | 4 | Operation is not granted. |
| `ake.admin.operation_not_granted` | 4 | Operation is not granted. |
| `ake.namespace.record_not_available` | 4 | Record is not available. |
| `ake.namespace.operation_not_granted` | 4 | Operation is not granted. |
| `ake.space.record_not_available` | 4 | Record is not available. |
| `ake.page.record_not_available` | 4 | Record is not available. |
| `ake.credential.record_not_available` | 4 | Record is not available. |
| `ake.compile.record_not_available` | 4 | Record is not available. |
| `ake.withdrawal.record_not_available` | 4 | Record is not available. |
| `ake.record.operation_not_granted` | 4 | Operation is not granted. |
| `ake.record.record_not_available` | 4 | Record is not available. |
| `ake.revision.record_not_available` | 4 | Record is not available. |
| `ake.generalize.operation_not_granted` | 4 | Operation is not granted. |
| `ake.generalize.record_not_available` | 4 | Record is not available. |
| `ake.restore.operation_not_granted` | 4 | Operation is not granted. |
| `ake.cli.unknown_environment_variable` | 2 | An AKE_ environment variable is not recognized. |
| `ake.cli.flag_unknown` | 2 | A flag is not recognized. |
| `ake.cli.flag_missing_value` | 2 | A flag that takes a value was given none. |
| `ake.cli.not_integer` | 2 | A numeric flag was not a whole number. |
| `ake.cli.file_unreadable` | 2 | The --body-file path could not be read. |
| `ake.config.out_of_range` | 2 | A configuration integer is outside its range. |
| `ake.config.path_not_absolute` | 2 | A configuration path is not absolute. |
| `ake.input.not_integer` | 2 | A field was not an integer. |
| `ake.input.not_string_or_null` | 2 | A field was not a string or null. |
| `ake.input.not_object_or_null` | 2 | A field was not an object or null. |
| `ake.remember.relation_rejected` | 2 | A link relation is not one of the known relations. |
| `ake.remember.link_missing` | 2 | A link names a page that is not in the space. |
| `ake.remember.kind_rejected` | 2 | A page kind is not one of the known kinds. |
| `ake.remember.status_too_long` | 2 | A status is one line of at most 120 characters. |
| `ake.cli.status_operands` | 2 | Give a page key and its status, in quotes when it has spaces. |
| `ake.section.heading_missing` | 2 | No heading of the page fits the section asked for. detail.text lists the headings. |
| `ake.section.heading_repeated` | 2 | Several headings of the page fit the section asked for. detail.text lists them. |
| `ake.remember.replace_missing` | 2 | The text to replace does not occur in the page. |
| `ake.remember.replace_repeated` | 2 | The text to replace occurs more than once. |
| `ake.remember.title_required` | 2 | A new page was given no title. |
| `ake.remember.body_required` | 2 | A new page was given no whole body. |
| `ake.storage.column_unknown` | 1 | A column name is not in the table. |
| `ake.input.not_array` | 2 | A field was not an array. |
| `ake.input.not_nonempty_strings` | 2 | An array holds a value that is not a non-empty string. |
| `ake.input.field_missing` | 2 | A required field is absent. |
| `ake.input.field_unknown` | 2 | A field is not in the contract. |
| `ake.input.not_string` | 2 | A field was not a string. |
| `ake.broker.process_inaccessible` | 3 | The broker lock names a process that cannot be inspected. |
| `ake.broker.endpoint_inaccessible` | 3 | The broker endpoint could not be probed. |
| `ake.broker.unreachable` | 6 | The local broker is not accepting connections. |
| `ake.admin.not_granted` | 4 | Unclassified AccessDenied at admin; detail.text holds the observed text. |
| `ake.credential.not_granted` | 4 | Unclassified AccessDenied at credential; detail.text holds the observed text. |
| `ake.generalize.not_granted` | 4 | Unclassified AccessDenied at generalize; detail.text holds the observed text. |
| `ake.namespace.not_granted` | 4 | Unclassified AccessDenied at namespace; detail.text holds the observed text. |
| `ake.record.not_granted` | 4 | Unclassified AccessDenied at record; detail.text holds the observed text. |
| `ake.restore.not_granted` | 4 | Unclassified AccessDenied at restore; detail.text holds the observed text. |
| `ake.serve.not_granted` | 4 | Unclassified AccessDenied at serve; detail.text holds the observed text. |
| `ake.query.budget_exceeded` | 3 | Unclassified BudgetExceeded at query; detail.text holds the observed text. |
| `ake.storage.budget_exceeded` | 3 | Unclassified BudgetExceeded at storage; detail.text holds the observed text. |
| `ake.query.unavailable` | 3 | Unclassified CapabilityUnavailable at query; detail.text holds the observed text. |
| `ake.broker.state_refused` | 3 | Unclassified Conflict at broker; detail.text holds the observed text. |
| `ake.commit.state_refused` | 3 | Unclassified Conflict at commit; detail.text holds the observed text. |
| `ake.compile.state_refused` | 3 | Unclassified Conflict at compile; detail.text holds the observed text. |
| `ake.credential.state_refused` | 3 | Unclassified Conflict at credential; detail.text holds the observed text. |
| `ake.idempotency.state_refused` | 3 | Unclassified Conflict at idempotency; detail.text holds the observed text. |
| `ake.identity.state_refused` | 3 | Unclassified Conflict at identity; detail.text holds the observed text. |
| `ake.import.state_refused` | 3 | Unclassified Conflict at import; detail.text holds the observed text. |
| `ake.output.state_refused` | 3 | Unclassified Conflict at output; detail.text holds the observed text. |
| `ake.policy.state_refused` | 3 | Unclassified Conflict at policy; detail.text holds the observed text. |
| `ake.query.state_refused` | 3 | Unclassified Conflict at query; detail.text holds the observed text. |
| `ake.restore.state_refused` | 3 | Unclassified Conflict at restore; detail.text holds the observed text. |
| `ake.revision.state_refused` | 3 | Unclassified Conflict at revision; detail.text holds the observed text. |
| `ake.storage.state_refused` | 3 | Unclassified Conflict at storage; detail.text holds the observed text. |
| `ake.store.state_refused` | 3 | Unclassified Conflict at store; detail.text holds the observed text. |
| `ake.withdrawal.state_refused` | 3 | Unclassified Conflict at withdrawal; detail.text holds the observed text. |
| `ake.credential.data_corrupt` | 1 | Unclassified CorruptData at credential; detail.text holds the observed text. |
| `ake.embedding.data_corrupt` | 1 | Unclassified CorruptData at embedding; detail.text holds the observed text. |
| `ake.maintain.data_corrupt` | 1 | Unclassified CorruptData at maintain; detail.text holds the observed text. |
| `ake.migrate.data_corrupt` | 1 | Unclassified CorruptData at migrate; detail.text holds the observed text. |
| `ake.page.data_corrupt` | 1 | Unclassified CorruptData at page; detail.text holds the observed text. |
| `ake.restore.data_corrupt` | 1 | Unclassified CorruptData at restore; detail.text holds the observed text. |
| `ake.storage.data_corrupt` | 1 | Unclassified CorruptData at storage; detail.text holds the observed text. |
| `ake.store.data_corrupt` | 1 | Unclassified CorruptData at store; detail.text holds the observed text. |
| `ake.storage.invariant_broken` | 1 | Unclassified Internal at storage; detail.text holds the observed text. |
| `ake.backup.input_rejected` | 2 | Unclassified InvalidInput at backup; detail.text holds the observed text. |
| `ake.base64.input_rejected` | 2 | Unclassified InvalidInput at base64; detail.text holds the observed text. |
| `ake.broker.input_rejected` | 2 | Unclassified InvalidInput at broker; detail.text holds the observed text. |
| `ake.capture.input_rejected` | 2 | Unclassified InvalidInput at capture; detail.text holds the observed text. |
| `ake.classification.input_rejected` | 2 | Unclassified InvalidInput at classification; detail.text holds the observed text. |
| `ake.cli.input_rejected` | 2 | Unclassified InvalidInput at cli; detail.text holds the observed text. |
| `ake.commit.input_rejected` | 2 | Unclassified InvalidInput at commit; detail.text holds the observed text. |
| `ake.compile.input_rejected` | 2 | Unclassified InvalidInput at compile; detail.text holds the observed text. |
| `ake.config.input_rejected` | 2 | Unclassified InvalidInput at config; detail.text holds the observed text. |
| `ake.credential.input_rejected` | 2 | Unclassified InvalidInput at credential; detail.text holds the observed text. |
| `ake.embedding.input_rejected` | 2 | Unclassified InvalidInput at embedding; detail.text holds the observed text. |
| `ake.evidence.input_rejected` | 2 | Unclassified InvalidInput at evidence; detail.text holds the observed text. |
| `ake.export.input_rejected` | 2 | Unclassified InvalidInput at export; detail.text holds the observed text. |
| `ake.forget.input_rejected` | 2 | Unclassified InvalidInput at forget; detail.text holds the observed text. |
| `ake.generalize.input_rejected` | 2 | Unclassified InvalidInput at generalize; detail.text holds the observed text. |
| `ake.get.input_rejected` | 2 | Unclassified InvalidInput at get; detail.text holds the observed text. |
| `ake.hex.input_rejected` | 2 | Unclassified InvalidInput at hex; detail.text holds the observed text. |
| `ake.import.input_rejected` | 2 | Unclassified InvalidInput at import; detail.text holds the observed text. |
| `ake.input.input_rejected` | 2 | Unclassified InvalidInput at input; detail.text holds the observed text. |
| `ake.json.input_rejected` | 2 | Unclassified InvalidInput at json; detail.text holds the observed text. |
| `ake.key.input_rejected` | 2 | Unclassified InvalidInput at key; detail.text holds the observed text. |
| `ake.maintain.input_rejected` | 2 | Unclassified InvalidInput at maintain; detail.text holds the observed text. |
| `ake.migrate.input_rejected` | 2 | Unclassified InvalidInput at migrate; detail.text holds the observed text. |
| `ake.namespace.input_rejected` | 2 | Unclassified InvalidInput at namespace; detail.text holds the observed text. |
| `ake.object.input_rejected` | 2 | Unclassified InvalidInput at object; detail.text holds the observed text. |
| `ake.output.input_rejected` | 2 | Unclassified InvalidInput at output; detail.text holds the observed text. |
| `ake.policy.input_rejected` | 2 | Unclassified InvalidInput at policy; detail.text holds the observed text. |
| `ake.query.input_rejected` | 2 | Unclassified InvalidInput at query; detail.text holds the observed text. |
| `ake.recall.input_rejected` | 2 | Unclassified InvalidInput at recall; detail.text holds the observed text. |
| `ake.record.input_rejected` | 2 | Unclassified InvalidInput at record; detail.text holds the observed text. |
| `ake.remember.input_rejected` | 2 | Unclassified InvalidInput at remember; detail.text holds the observed text. |
| `ake.request.input_rejected` | 2 | Unclassified InvalidInput at request; detail.text holds the observed text. |
| `ake.restore.input_rejected` | 2 | Unclassified InvalidInput at restore; detail.text holds the observed text. |
| `ake.revision.input_rejected` | 2 | Unclassified InvalidInput at revision; detail.text holds the observed text. |
| `ake.space.input_rejected` | 2 | Unclassified InvalidInput at space; detail.text holds the observed text. |
| `ake.store.input_rejected` | 2 | Unclassified InvalidInput at store; detail.text holds the observed text. |
| `ake.test.input_rejected` | 2 | Unclassified InvalidInput at test; detail.text holds the observed text. |
| `ake.time.input_rejected` | 2 | Unclassified InvalidInput at time; detail.text holds the observed text. |
| `ake.withdrawal.input_rejected` | 2 | Unclassified InvalidInput at withdrawal; detail.text holds the observed text. |
| `ake.compile.missing` | 4 | Unclassified NotFound at compile; detail.text holds the observed text. |
| `ake.credential.missing` | 4 | Unclassified NotFound at credential; detail.text holds the observed text. |
| `ake.generalize.missing` | 4 | Unclassified NotFound at generalize; detail.text holds the observed text. |
| `ake.namespace.missing` | 4 | Unclassified NotFound at namespace; detail.text holds the observed text. |
| `ake.page.missing` | 4 | Unclassified NotFound at page; detail.text holds the observed text. |
| `ake.record.missing` | 4 | Unclassified NotFound at record; detail.text holds the observed text. |
| `ake.revision.missing` | 4 | Unclassified NotFound at revision; detail.text holds the observed text. |
| `ake.space.missing` | 4 | Unclassified NotFound at space; detail.text holds the observed text. |
| `ake.withdrawal.missing` | 4 | Unclassified NotFound at withdrawal; detail.text holds the observed text. |
| `ake.broker.os_rejected` | 6 | Unclassified Unavailable at broker; detail.text holds the observed text. |
| `ake.credential.os_rejected` | 6 | Unclassified Unavailable at credential; detail.text holds the observed text. |
| `ake.query.os_rejected` | 6 | Unclassified Unavailable at query; detail.text holds the observed text. |
| `ake.random.os_rejected` | 6 | Unclassified Unavailable at random; detail.text holds the observed text. |
| `ake.storage.os_rejected` | 6 | Unclassified Unavailable at storage; detail.text holds the observed text. |
| `ake.internal.input_rejected` | 2 | Unclassified usage with no registered stage. |
| `ake.internal.not_granted` | 4 | Unclassified denial with no registered stage. |
| `ake.internal.missing` | 4 | Unclassified absence with no registered stage. |
| `ake.internal.state_refused` | 3 | Unclassified refusal with no registered stage. |
| `ake.internal.os_rejected` | 6 | Unclassified unavailable failure with no registered stage. |
| `ake.internal.data_corrupt` | 1 | Unclassified corrupt data with no registered stage. |
| `ake.internal.unavailable` | 3 | Unclassified capability refusal with no registered stage. |
| `ake.internal.budget_exceeded` | 3 | Unclassified budget refusal with no registered stage. |
| `ake.internal.invariant_broken` | 1 | Unclassified internal failure with no registered stage. |
| `ake.trace.replaced` | 2 | A trace id was missing or malformed and was replaced. Logged, not a failed call. |
| `ake.os.call_rejected` | 6 | The operating system rejected a call. detail.text is the OS text. |
| `ake.output.cleanup_failed` | 1 | The operation failed and a following cleanup also failed. |
