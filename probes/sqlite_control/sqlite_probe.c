/* Serialized SQLite WAL control. Not a production backend. */
#include <sqlite3.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <windows.h>

static sqlite3 *database;
static char database_path[MAX_PATH];
static volatile LONG in_flight;
static volatile LONG max_in_flight;
static volatile LONG failures;

static void enter_flight(void) {
    LONG now = InterlockedIncrement(&in_flight);
    LONG previous;
    do {
        previous = max_in_flight;
        if (now <= previous) {
            return;
        }
    } while (InterlockedCompareExchange(&max_in_flight, now, previous) != previous);
}

static int exec_db(sqlite3 *connection, const char *sql) {
    char *error = NULL;
    int status = sqlite3_exec(connection, sql, NULL, NULL, &error);
    if (error != NULL) {
        sqlite3_free(error);
    }
    return status;
}

static int exec_sql(const char *sql) {
    return exec_db(database, sql);
}

static DWORD WINAPI worker(LPVOID argument) {
    int worker_id = (int)(INT_PTR)argument;
    sqlite3 *connection = NULL;
    if (sqlite3_open(database_path, &connection) != SQLITE_OK) {
        InterlockedIncrement(&failures);
        return 0;
    }
    sqlite3_busy_timeout(connection, 30000);
    for (int row = 0; row < 4; row++) {
        char sql[256];
        if (exec_db(connection, "BEGIN IMMEDIATE") != SQLITE_OK) {
            InterlockedIncrement(&failures);
            sqlite3_close(connection);
            return 0;
        }
        enter_flight();
        snprintf(sql, sizeof(sql),
                 "INSERT INTO records(id, body) VALUES ('w%d-r%d', randomblob(256))",
                 worker_id, row);
        int inserted = exec_db(connection, sql);
        Sleep(30);
        InterlockedDecrement(&in_flight);
        if (inserted != SQLITE_OK || exec_db(connection, "COMMIT") != SQLITE_OK) {
            exec_db(connection, "ROLLBACK");
            InterlockedIncrement(&failures);
        }
    }
    sqlite3_close(connection);
    return 0;
}

static long long count_rows(void) {
    sqlite3_stmt *statement = NULL;
    long long count = -1;
    if (sqlite3_prepare_v2(database, "SELECT count(*) FROM records", -1, &statement, NULL) != SQLITE_OK) {
        return -2;
    }
    if (sqlite3_step(statement) == SQLITE_ROW) {
        count = sqlite3_column_int64(statement, 0);
    }
    sqlite3_finalize(statement);
    return count;
}

int main(void) {
    char directory[MAX_PATH];
    DWORD started = GetTickCount();
    if (GetTempPathA(MAX_PATH, directory) == 0) {
        printf("{\"engine\":\"sqlite\",\"status\":\"temp_failed\"}\n");
        return 1;
    }
    snprintf(database_path, sizeof(database_path), "%ssqlite-ake-probe-%lu.db", directory, GetCurrentProcessId());
    DeleteFileA(database_path);
    if (sqlite3_open(database_path, &database) != SQLITE_OK) {
        printf("{\"engine\":\"sqlite\",\"status\":\"open_failed\"}\n");
        return 1;
    }
    sqlite3_busy_timeout(database, 5000);
    if (exec_sql("PRAGMA journal_mode = WAL") != SQLITE_OK ||
        exec_sql("PRAGMA synchronous = FULL") != SQLITE_OK ||
        exec_sql("CREATE TABLE records (id TEXT PRIMARY KEY, body BLOB NOT NULL)") != SQLITE_OK) {
        printf("{\"engine\":\"sqlite\",\"status\":\"schema_failed\"}\n");
        sqlite3_close(database);
        return 1;
    }
    const char *journal = "unknown";
    sqlite3_stmt *statement = NULL;
    char journal_copy[64] = "unknown";
    char synchronous_copy[64] = "unknown";
    if (sqlite3_prepare_v2(database, "PRAGMA journal_mode", -1, &statement, NULL) == SQLITE_OK &&
        sqlite3_step(statement) == SQLITE_ROW) {
        journal = (const char *)sqlite3_column_text(statement, 0);
        snprintf(journal_copy, sizeof(journal_copy), "%s", journal != NULL ? journal : "null");
    }
    sqlite3_finalize(statement);
    statement = NULL;
    if (sqlite3_prepare_v2(database, "PRAGMA synchronous", -1, &statement, NULL) == SQLITE_OK &&
        sqlite3_step(statement) == SQLITE_ROW) {
        if (sqlite3_column_type(statement, 0) == SQLITE_INTEGER) {
            snprintf(synchronous_copy, sizeof(synchronous_copy), "%d", sqlite3_column_int(statement, 0));
        } else {
            const char *synchronous = (const char *)sqlite3_column_text(statement, 0);
            snprintf(synchronous_copy, sizeof(synchronous_copy), "%s", synchronous != NULL ? synchronous : "null");
        }
    }
    sqlite3_finalize(statement);
    const char *source_id = "unknown";
    char source_copy[160] = {0};
    if (sqlite3_prepare_v2(database, "SELECT sqlite_source_id()", -1, &statement, NULL) == SQLITE_OK &&
        sqlite3_step(statement) == SQLITE_ROW) {
        source_id = (const char *)sqlite3_column_text(statement, 0);
    }
    snprintf(source_copy, sizeof(source_copy), "%s", source_id != NULL ? source_id : "null");
    sqlite3_finalize(statement);

    HANDLE threads[8];
    DWORD overlap_started = GetTickCount();
    for (int worker_id = 0; worker_id < 8; worker_id++) {
        threads[worker_id] = CreateThread(NULL, 0, worker, (LPVOID)(INT_PTR)worker_id, 0, NULL);
    }
    WaitForMultipleObjects(8, threads, TRUE, 60000);
    for (int worker_id = 0; worker_id < 8; worker_id++) {
        CloseHandle(threads[worker_id]);
    }
    DWORD overlap_ms = GetTickCount() - overlap_started;
    long long before = count_rows();
    sqlite3_close(database);
    database = NULL;
    if (sqlite3_open(database_path, &database) != SQLITE_OK) {
        printf("{\"engine\":\"sqlite\",\"status\":\"reopen_failed\"}\n");
        return 1;
    }
    long long after = count_rows();
    sqlite3_close(database);
    DeleteFileA(database_path);
    char wal_path[MAX_PATH];
    snprintf(wal_path, sizeof(wal_path), "%s-wal", database_path);
    DeleteFileA(wal_path);
    char shm_path[MAX_PATH];
    snprintf(shm_path, sizeof(shm_path), "%s-shm", database_path);
    DeleteFileA(shm_path);
    printf(
        "{\"engine\":\"sqlite\",\"status\":\"measured\",\"writer_model\":\"wal_single_writer\",\"journal_mode\":\"%s\",\"synchronous\":\"%s\",\"source_id\":\"%s\",\"workers\":8,\"transactions_per_worker\":4,\"payload_bytes\":256,\"sleep_inside_txn_ms\":30,\"max_in_flight\":%ld,\"overlap_failures\":%ld,\"overlap_ms\":%lu,\"rows_before_reopen\":%lld,\"rows_after_reopen\":%lld,\"elapsed_ms\":%lu}\n",
        journal_copy, synchronous_copy, source_copy, max_in_flight, failures, overlap_ms, before, after,
        GetTickCount() - started);
    return failures == 0 ? 0 : 1;
}
