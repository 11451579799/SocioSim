use arrow::array::{Float64Array, UInt64Array};
use arrow::datatypes::{DataType, Field, Schema};
use arrow::record_batch::RecordBatch;
use arrow::util::display::array_value_to_string;
use datafusion::prelude::{ParquetReadOptions, SessionContext};
use parquet::arrow::ArrowWriter;
use rusqlite::{Connection, params};
use sim_core::TickReport;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum DataError {
    #[error("SQLite error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("Arrow error: {0}")]
    Arrow(#[from] arrow::error::ArrowError),
    #[error("Parquet error: {0}")]
    Parquet(#[from] parquet::errors::ParquetError),
    #[error("DataFusion error: {0}")]
    DataFusion(#[from] datafusion::error::DataFusionError),
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
}

/// Columnar Arrow/Parquet 60 + DataFusion 56 + SQLite 0.43 experiment store.
/// Enables instant SQL analytics & time-travel replay without JSON overhead.
pub struct DataLakeStore {
    conn: Connection,
    root_dir: PathBuf,
}

impl DataLakeStore {
    pub fn open<P: AsRef<Path>>(root_dir: P) -> Result<Self, DataError> {
        let dir = root_dir.as_ref().to_path_buf();
        std::fs::create_dir_all(&dir)?;
        let conn = Connection::open(dir.join("experiments.sqlite"))?;
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS runs (
                run_id TEXT PRIMARY KEY,
                allocator TEXT NOT NULL,
                world_seed INTEGER NOT NULL,
                ticks INTEGER NOT NULL,
                parquet_path TEXT NOT NULL
            );",
        )?;
        Ok(Self {
            conn,
            root_dir: dir,
        })
    }

    /// Writes a full simulation trajectory directly into columnar Parquet 60 format.
    pub fn write_run_parquet(
        &self,
        run_id: &str,
        allocator: &str,
        world_seed: u64,
        reports: &[TickReport],
    ) -> Result<PathBuf, DataError> {
        let schema = Arc::new(Schema::new(vec![
            Field::new("tick", DataType::UInt64, false),
            Field::new("nominal_gdp", DataType::Float64, false),
            Field::new("real_gdp", DataType::Float64, false),
            Field::new("inflation_monthly", DataType::Float64, false),
            Field::new("unemployment_rate", DataType::Float64, false),
            Field::new("shortage_ratio", DataType::Float64, false),
            Field::new("general_profit_rate", DataType::Float64, false),
            Field::new("occ", DataType::Float64, false),
            Field::new("stock_index", DataType::Float64, false),
            Field::new("social_stability", DataType::Float64, false),
            Field::new("carbon_temp", DataType::Float64, false),
            Field::new("bottleneck", DataType::Float64, false),
        ]));

        let batch = RecordBatch::try_new(
            schema.clone(),
            vec![
                Arc::new(UInt64Array::from_iter_values(
                    reports.iter().map(|r| r.tick),
                )),
                Arc::new(Float64Array::from_iter_values(
                    reports.iter().map(|r| r.nominal_gdp),
                )),
                Arc::new(Float64Array::from_iter_values(
                    reports.iter().map(|r| r.real_gdp),
                )),
                Arc::new(Float64Array::from_iter_values(
                    reports.iter().map(|r| r.inflation_monthly),
                )),
                Arc::new(Float64Array::from_iter_values(
                    reports.iter().map(|r| r.unemployment_rate),
                )),
                Arc::new(Float64Array::from_iter_values(
                    reports.iter().map(|r| r.shortage_ratio),
                )),
                Arc::new(Float64Array::from_iter_values(
                    reports.iter().map(|r| r.marxian.general_profit_rate),
                )),
                Arc::new(Float64Array::from_iter_values(
                    reports.iter().map(|r| r.marxian.organic_composition_occ),
                )),
                Arc::new(Float64Array::from_iter_values(
                    reports.iter().map(|r| r.finance.stock_index),
                )),
                Arc::new(Float64Array::from_iter_values(
                    reports.iter().map(|r| r.politics.social_stability_index),
                )),
                Arc::new(Float64Array::from_iter_values(
                    reports.iter().map(|r| r.ecology.temperature_anomaly_c),
                )),
                Arc::new(Float64Array::from_iter_values(
                    reports.iter().map(|r| r.supply_chain_bottleneck),
                )),
            ],
        )?;

        let pq_path = self.root_dir.join(format!("{run_id}.parquet"));
        let file = File::create(&pq_path)?;
        let mut writer = ArrowWriter::try_new(file, schema, None)?;
        writer.write(&batch)?;
        writer.close()?;

        self.conn.execute(
            "INSERT OR REPLACE INTO runs (run_id, allocator, world_seed, ticks, parquet_path)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                run_id,
                allocator,
                world_seed as i64,
                reports.len() as i64,
                pq_path.to_string_lossy().to_string()
            ],
        )?;
        Ok(pq_path)
    }

    /// Queries persisted Parquet runs via DataFusion 56 SQL engine.
    pub async fn query_run_sql(
        &self,
        run_id: &str,
        sql: &str,
    ) -> Result<Vec<RecordBatch>, DataError> {
        let pq_path = self.root_dir.join(format!("{run_id}.parquet"));
        let ctx = SessionContext::new();
        ctx.register_parquet(
            "ticks",
            pq_path.to_string_lossy().as_ref(),
            ParquetReadOptions::default(),
        )
        .await?;
        let df = ctx.sql(sql).await?;
        Ok(df.collect().await?)
    }

    /// Queries persisted Parquet runs via DataFusion 56 and formats tabular headers + string rows for native UI tables.
    pub async fn query_run_table_preview(
        &self,
        run_id: &str,
        sql: &str,
        max_rows: usize,
    ) -> Result<(Vec<String>, Vec<Vec<String>>), DataError> {
        let batches = self.query_run_sql(run_id, sql).await?;
        let Some(first) = batches.first() else {
            return Ok((Vec::new(), Vec::new()));
        };
        let headers: Vec<String> = first
            .schema()
            .fields()
            .iter()
            .map(|f| f.name().clone())
            .collect();
        let mut rows = Vec::new();
        'outer: for batch in &batches {
            for r in 0..batch.num_rows() {
                if rows.len() >= max_rows {
                    break 'outer;
                }
                let mut row = Vec::with_capacity(batch.num_columns());
                for c in 0..batch.num_columns() {
                    let s =
                        array_value_to_string(batch.column(c), r).unwrap_or_else(|_| "NULL".into());
                    row.push(s);
                }
                rows.push(row);
            }
        }
        Ok((headers, rows))
    }
}

/// Queries any persisted Parquet 60 file directly with DataFusion 56 without holding `!Sync` SQLite handles across `.await`.
pub async fn query_parquet_table_preview(
    parquet_path: &Path,
    sql: &str,
    max_rows: usize,
) -> Result<(Vec<String>, Vec<Vec<String>>), DataError> {
    let ctx = SessionContext::new();
    ctx.register_parquet(
        "ticks",
        parquet_path.to_string_lossy().as_ref(),
        ParquetReadOptions::default(),
    )
    .await?;
    let df = ctx.sql(sql).await?;
    let batches = df.collect().await?;
    let Some(first) = batches.first() else {
        return Ok((Vec::new(), Vec::new()));
    };
    let headers: Vec<String> = first
        .schema()
        .fields()
        .iter()
        .map(|f| f.name().clone())
        .collect();
    let mut rows = Vec::new();
    'outer: for batch in &batches {
        for r in 0..batch.num_rows() {
            if rows.len() >= max_rows {
                break 'outer;
            }
            let mut row = Vec::with_capacity(batch.num_columns());
            for c in 0..batch.num_columns() {
                let s = array_value_to_string(batch.column(c), r).unwrap_or_else(|_| "NULL".into());
                row.push(s);
            }
            rows.push(row);
        }
    }
    Ok((headers, rows))
}
