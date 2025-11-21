use anyhow::{Result, Context};
use snowflake_api::{SnowflakeApi, QueryResult, FieldSchema};
use arrow_array::RecordBatch;
use colored::*;
use indicatif::{ProgressBar, ProgressStyle};
use std::time::Duration;
use std::fs::File;
use std::io::Write;
use csv::Writer;

pub async fn execute_query(client: &mut SnowflakeApi, query: &str, output_json: bool) -> Result<()> {
    let spinner = if !output_json {
        let pb = ProgressBar::new_spinner();
        pb.set_style(ProgressStyle::default_spinner()
            .template("{spinner:.cyan} {msg}")
            .unwrap());
        pb.set_message("Executing query...");
        pb.enable_steady_tick(Duration::from_millis(100));
        Some(pb)
    } else {
        None
    };
    
    let result = client.exec(query).await?;
    
    if let Some(pb) = spinner {
        pb.finish_and_clear();
    }
    
    if output_json {
        display_results_json(&result)?;
    } else {
        display_results(&result);
    }
    
    Ok(())
}

pub async fn list_databases(client: &mut SnowflakeApi, output_json: bool) -> Result<()> {
    let query = "SHOW DATABASES";
    let result = client.exec(query).await?;
    
    if output_json {
        display_results_json(&result)?;
    } else {
        println!("\n{}", "Databases".bright_blue().bold());
        display_results(&result);
    }
    
    Ok(())
}

pub async fn list_tables(client: &mut SnowflakeApi, database: Option<&str>, schema: Option<&str>, output_json: bool) -> Result<()> {
    let mut query = String::from("SHOW TABLES");
    
    if let Some(db) = database {
        if let Some(sch) = schema {
            query.push_str(&format!(" IN {}.{}", db, sch));
        } else {
            query.push_str(&format!(" IN DATABASE {}", db));
        }
    } else if let Some(sch) = schema {
        query.push_str(&format!(" IN SCHEMA {}", sch));
    }
    
    let result = client.exec(&query).await?;
    
    if output_json {
        display_results_json(&result)?;
    } else {
        let filter_desc = match (database, schema) {
            (Some(d), Some(s)) => format!(" in {}.{}", d.bright_white(), s.bright_white()),
            (Some(d), None) => format!(" in database {}", d.bright_white()),
            (None, Some(s)) => format!(" in schema {}", s.bright_white()),
            _ => String::new(),
        };
        println!("\n{}{}", "Tables".bright_blue().bold(), filter_desc);
        display_results(&result);
    }
    
    Ok(())
}

pub async fn list_columns(
    client: &mut SnowflakeApi,
    table: &str,
    database: Option<&str>,
    schema: Option<&str>,
    output_json: bool,
) -> Result<()> {
    let table_ref = if let Some(db) = database {
        if let Some(sch) = schema {
            format!("{}.{}.{}", db, sch, table)
        } else {
            format!("{}.{}", db, table)
        }
    } else if let Some(sch) = schema {
        format!("{}.{}", sch, table)
    } else {
        table.to_string()
    };
    
    let query = format!("DESCRIBE TABLE {}", table_ref);
    let result = client.exec(&query).await?;
    
    if output_json {
        display_results_json(&result)?;
    } else {
        println!("\n{} {}", "Columns for".bright_blue().bold(), table_ref.bright_green());
        display_results(&result);
    }
    
    Ok(())
}

pub async fn list_schemas(client: &mut SnowflakeApi, database: Option<&str>, output_json: bool) -> Result<()> {
    let query = if let Some(db) = database {
        format!("SHOW SCHEMAS IN DATABASE {}", db)
    } else {
        "SHOW SCHEMAS".to_string()
    };
    
    let result = client.exec(&query).await?;
    
    if output_json {
        display_results_json(&result)?;
    } else {
        let db_desc = database
            .map(|d| format!(" in database {}", d.bright_white()))
            .unwrap_or_default();
        println!("\n{}{}", "Schemas".bright_blue().bold(), db_desc);
        display_results(&result);
    }
    
    Ok(())
}

pub async fn list_warehouses(client: &mut SnowflakeApi, output_json: bool) -> Result<()> {
    let query = "SHOW WAREHOUSES";
    let result = client.exec(query).await?;
    
    if output_json {
        display_results_json(&result)?;
    } else {
        println!("\n{}", "Warehouses".bright_blue().bold());
        display_results(&result);
    }
    
    Ok(())
}

fn display_results(result: &QueryResult) {
    match result {
        QueryResult::Arrow(batches) => {
            if batches.is_empty() {
                println!("  {}", "No results found".dimmed());
                return;
            }
            
            let total_rows: usize = batches.iter().map(|b| b.num_rows()).sum();
            
            for (batch_idx, batch) in batches.iter().enumerate() {
                if batch_idx == 0 {
                    print_batch_table_colored(batch, true);
                } else {
                    print_batch_table_colored(batch, false);
                }
            }
            
            println!("\n  {} {}", "Total:".dimmed(), total_rows.to_string().bright_white());
        }
        QueryResult::Json(json_result) => {
            // Snowflake returns data as array of arrays
            if let Some(rows_array) = json_result.value.as_array() {
                if !rows_array.is_empty() {
                    print_snowflake_json_table_colored(&json_result.value, &json_result.schema);
                    println!("\n  {} {}", "Total:".dimmed(), rows_array.len().to_string().bright_white());
                } else {
                    println!("  {}", "No results found".dimmed());
                }
            } else {
                println!("  Result: {}", json_result.value);
            }
        }
        QueryResult::Empty => {
            println!("  {}", "Query executed successfully (no results)".green());
        }
    }
}

fn display_results_json(result: &QueryResult) -> Result<()> {
    match result {
        QueryResult::Arrow(batches) => {
            let mut all_rows = Vec::new();
            
            for batch in batches {
                let mut rows = convert_batch_to_json(batch)?;
                all_rows.append(&mut rows);
            }
            
            println!("{}", serde_json::to_string_pretty(&all_rows)?);
        }
        QueryResult::Json(json_result) => {
            println!("{}", serde_json::to_string_pretty(&json_result.value)?);
        }
        QueryResult::Empty => {
            println!("[]");
        }
    }
    
    Ok(())
}

fn convert_batch_to_json(batch: &RecordBatch) -> Result<Vec<serde_json::Value>> {
    use serde_json::json;
    let mut rows = Vec::new();
    let num_rows = batch.num_rows();
    let num_cols = batch.num_columns();
    
    for row_idx in 0..num_rows {
        let mut row = serde_json::Map::new();
        
        for col_idx in 0..num_cols {
            let column = batch.column(col_idx);
            let schema = batch.schema();
            let field = schema.field(col_idx);
            let col_name = field.name();
            
            let value = if column.is_null(row_idx) {
                json!(null)
            } else if let Some(string_array) = column.as_any().downcast_ref::<arrow_array::StringArray>() {
                json!(string_array.value(row_idx))
            } else if let Some(int64_array) = column.as_any().downcast_ref::<arrow_array::Int64Array>() {
                json!(int64_array.value(row_idx))
            } else if let Some(int32_array) = column.as_any().downcast_ref::<arrow_array::Int32Array>() {
                json!(int32_array.value(row_idx))
            } else if let Some(int16_array) = column.as_any().downcast_ref::<arrow_array::Int16Array>() {
                json!(int16_array.value(row_idx))
            } else if let Some(int8_array) = column.as_any().downcast_ref::<arrow_array::Int8Array>() {
                json!(int8_array.value(row_idx))
            } else if let Some(float64_array) = column.as_any().downcast_ref::<arrow_array::Float64Array>() {
                json!(float64_array.value(row_idx))
            } else if let Some(float32_array) = column.as_any().downcast_ref::<arrow_array::Float32Array>() {
                json!(float32_array.value(row_idx))
            } else if let Some(bool_array) = column.as_any().downcast_ref::<arrow_array::BooleanArray>() {
                json!(bool_array.value(row_idx))
            } else if let Some(date32_array) = column.as_any().downcast_ref::<arrow_array::Date32Array>() {
                json!(date32_array.value(row_idx))
            } else if let Some(timestamp_array) = column.as_any().downcast_ref::<arrow_array::TimestampSecondArray>() {
                json!(timestamp_array.value(row_idx))
            } else {
                json!(null)
            };
            
            row.insert(col_name.to_string(), value);
        }
        
        rows.push(json!(row));
    }
    
    Ok(rows)
}

fn print_batch_table_colored(batch: &RecordBatch, print_headers: bool) {
    let num_rows = batch.num_rows();
    let num_cols = batch.num_columns();
    
    if num_rows == 0 || num_cols == 0 {
        return;
    }
    
    let mut table_data = Vec::new();
    
    if print_headers {
        let headers: Vec<String> = (0..num_cols)
            .map(|i| batch.schema().field(i).name().to_string())
            .collect();
        table_data.push(headers);
    }
    
    for row_idx in 0..num_rows {
        let mut row_data = Vec::new();
        
        for col_idx in 0..num_cols {
            let column = batch.column(col_idx);
            
            let value = if column.is_null(row_idx) {
                "NULL".to_string()
            } else if let Some(string_array) = column.as_any().downcast_ref::<arrow_array::StringArray>() {
                string_array.value(row_idx).to_string()
            } else if let Some(int64_array) = column.as_any().downcast_ref::<arrow_array::Int64Array>() {
                int64_array.value(row_idx).to_string()
            } else if let Some(int32_array) = column.as_any().downcast_ref::<arrow_array::Int32Array>() {
                int32_array.value(row_idx).to_string()
            } else if let Some(int16_array) = column.as_any().downcast_ref::<arrow_array::Int16Array>() {
                int16_array.value(row_idx).to_string()
            } else if let Some(int8_array) = column.as_any().downcast_ref::<arrow_array::Int8Array>() {
                int8_array.value(row_idx).to_string()
            } else if let Some(float64_array) = column.as_any().downcast_ref::<arrow_array::Float64Array>() {
                float64_array.value(row_idx).to_string()
            } else if let Some(float32_array) = column.as_any().downcast_ref::<arrow_array::Float32Array>() {
                float32_array.value(row_idx).to_string()
            } else if let Some(bool_array) = column.as_any().downcast_ref::<arrow_array::BooleanArray>() {
                bool_array.value(row_idx).to_string()
            } else if let Some(date32_array) = column.as_any().downcast_ref::<arrow_array::Date32Array>() {
                // Convert days since epoch to readable date
                let days = date32_array.value(row_idx);
                format!("{}", days)
            } else if let Some(timestamp_array) = column.as_any().downcast_ref::<arrow_array::TimestampSecondArray>() {
                let ts = timestamp_array.value(row_idx);
                format!("{}", ts)
            } else {
                // Try to extract string representation for unknown types
                "".to_string()
            };
            
            row_data.push(value);
        }
        
        table_data.push(row_data);
    }
    
    print_colored_table(&table_data, print_headers);
}

fn print_snowflake_json_table_colored(value: &serde_json::Value, schema: &[FieldSchema]) {
    // Snowflake returns data as array of arrays
    if let Some(rows) = value.as_array() {
        if rows.is_empty() {
            return;
        }
        
        // For databases, tables, schemas - show simplified list
        let name_index = schema.iter().position(|f| f.name.to_lowercase() == "name");
        let owner_index = schema.iter().position(|f| f.name.to_lowercase() == "owner");
        let comment_index = schema.iter().position(|f| f.name.to_lowercase() == "comment");
        
        for row in rows {
            if let Some(row_array) = row.as_array() {
                // Extract the name (primary field)
                if let Some(idx) = name_index {
                    if let Some(name_val) = row_array.get(idx) {
                        let name = match name_val {
                            serde_json::Value::String(s) => s.clone(),
                            v => v.to_string().trim_matches('"').to_string(),
                        };
                        
                        print!("  • {}", name.bright_green());
                        
                        // Add owner if available and not empty
                        if let Some(owner_idx) = owner_index {
                            if let Some(owner_val) = row_array.get(owner_idx) {
                                if let serde_json::Value::String(s) = owner_val {
                                    if !s.is_empty() {
                                        print!(" {}", format!("({})", s).dimmed());
                                    }
                                }
                            }
                        }
                        
                        // Add comment if available and not empty
                        if let Some(comment_idx) = comment_index {
                            if let Some(comment_val) = row_array.get(comment_idx) {
                                if let serde_json::Value::String(s) = comment_val {
                                    if !s.is_empty() {
                                        print!(" - {}", s.white());
                                    }
                                }
                            }
                        }
                        
                        println!();
                    }
                } else {
                    // Fallback to showing first non-null column
                    for (i, cell) in row_array.iter().enumerate() {
                        if let serde_json::Value::String(s) = cell {
                            if !s.is_empty() && s != "N" && s != "Y" {
                                println!("  • {}", s.bright_green());
                                break;
                            }
                        }
                    }
                }
            }
        }
    }
}

fn print_colored_table(data: &[Vec<String>], with_header: bool) {
    if data.is_empty() {
        return;
    }
    
    let num_cols = data[0].len();
    let mut col_widths = vec![0; num_cols];
    
    // Calculate column widths
    for row in data {
        for (i, cell) in row.iter().enumerate() {
            col_widths[i] = col_widths[i].max(cell.len());
        }
    }
    
    // Print table
    for (i, row) in data.iter().enumerate() {
        if with_header && i == 0 {
            // Print header with special formatting
            print!("  ");
            for (j, cell) in row.iter().enumerate() {
                if j > 0 {
                    print!(" │ ");
                }
                print!("{:width$}", cell.bright_cyan().bold(), width = col_widths[j]);
            }
            println!();
            
            // Print separator line
            print!("  ");
            for (j, width) in col_widths.iter().enumerate() {
                if j > 0 {
                    print!("─┼─");
                }
                print!("{}", "─".repeat(*width).dimmed());
            }
            println!();
        } else {
            // Print data rows
            print!("  ");
            for (j, cell) in row.iter().enumerate() {
                if j > 0 {
                    print!(" │ ");
                }
                
                // Color certain values differently but pad based on original length
                if cell == "NULL" {
                    print!("{:width$}", cell.dimmed(), width = col_widths[j]);
                } else if cell.parse::<f64>().is_ok() {
                    print!("{:width$}", cell.yellow(), width = col_widths[j]);
                } else if cell == "true" || cell == "false" {
                    print!("{:width$}", cell.green(), width = col_widths[j]);
                } else {
                    print!("{:width$}", cell.white(), width = col_widths[j]);
                }
            }
            println!();
        }
    }
}

pub async fn export_to_csv(
    client: &mut SnowflakeApi,
    source: &str,
    output_path: &str,
    is_table: bool,
    include_header: bool,
) -> Result<()> {
    println!("{} Exporting data to CSV...", "→".bright_blue());
    
    // Build query
    let query = if is_table {
        format!("SELECT * FROM {}", source)
    } else {
        source.to_string()
    };
    
    println!("  Query: {}", query.dimmed());
    
    // Execute query with progress
    let spinner = ProgressBar::new_spinner();
    spinner.set_style(ProgressStyle::default_spinner()
        .template("{spinner:.cyan} {msg}")
        .unwrap());
    spinner.set_message("Executing query...");
    spinner.enable_steady_tick(Duration::from_millis(100));
    
    let result = client.exec(&query).await?;
    spinner.finish_and_clear();
    
    // Open output file
    let file = File::create(output_path)
        .context(format!("Failed to create output file: {}", output_path))?;
    let mut writer = Writer::from_writer(file);
    
    let mut total_rows = 0usize;
    
    match result {
        QueryResult::Arrow(batches) => {
            if batches.is_empty() {
                println!("  {} No data to export", "⚠".yellow());
                return Ok(());
            }
            
            // Write header if requested
            if include_header && !batches.is_empty() {
                let schema = batches[0].schema();
                let headers: Vec<String> = (0..schema.fields().len())
                    .map(|i| schema.field(i).name().to_string())
                    .collect();
                writer.write_record(&headers)?;
            }
            
            // Write data rows
            let progress = ProgressBar::new(batches.iter().map(|b| b.num_rows()).sum::<usize>() as u64);
            progress.set_style(ProgressStyle::default_bar()
                .template("{spinner:.green} [{bar:40.cyan/blue}] {pos}/{len} rows")
                .unwrap());
            
            for batch in batches {
                for row_idx in 0..batch.num_rows() {
                    let mut row_data = Vec::new();
                    
                    for col_idx in 0..batch.num_columns() {
                        let column = batch.column(col_idx);
                        
                        let value = if column.is_null(row_idx) {
                            String::new() // Empty string for NULL
                        } else if let Some(string_array) = column.as_any().downcast_ref::<arrow_array::StringArray>() {
                            string_array.value(row_idx).to_string()
                        } else if let Some(int64_array) = column.as_any().downcast_ref::<arrow_array::Int64Array>() {
                            int64_array.value(row_idx).to_string()
                        } else if let Some(int32_array) = column.as_any().downcast_ref::<arrow_array::Int32Array>() {
                            int32_array.value(row_idx).to_string()
                        } else if let Some(float64_array) = column.as_any().downcast_ref::<arrow_array::Float64Array>() {
                            float64_array.value(row_idx).to_string()
                        } else if let Some(bool_array) = column.as_any().downcast_ref::<arrow_array::BooleanArray>() {
                            bool_array.value(row_idx).to_string()
                        } else {
                            String::new()
                        };
                        
                        row_data.push(value);
                    }
                    
                    writer.write_record(&row_data)?;
                    total_rows += 1;
                    progress.inc(1);
                }
            }
            
            progress.finish_and_clear();
        }
        QueryResult::Json(json_result) => {
            if let Some(rows) = json_result.value.as_array() {
                if rows.is_empty() {
                    println!("  {} No data to export", "⚠".yellow());
                    return Ok(());
                }
                
                // Write header if requested
                if include_header && !json_result.schema.is_empty() {
                    let headers: Vec<String> = json_result.schema.iter()
                        .map(|f| f.name.clone())
                        .collect();
                    writer.write_record(&headers)?;
                }
                
                // Write data rows
                let progress = ProgressBar::new(rows.len() as u64);
                progress.set_style(ProgressStyle::default_bar()
                    .template("{spinner:.green} [{bar:40.cyan/blue}] {pos}/{len} rows")
                    .unwrap());
                
                for row in rows {
                    if let Some(row_array) = row.as_array() {
                        let row_data: Vec<String> = row_array.iter()
                            .map(|v| match v {
                                serde_json::Value::Null => String::new(),
                                serde_json::Value::String(s) => s.clone(),
                                other => other.to_string().trim_matches('"').to_string(),
                            })
                            .collect();
                        
                        writer.write_record(&row_data)?;
                        total_rows += 1;
                        progress.inc(1);
                    }
                }
                
                progress.finish_and_clear();
            }
        }
        QueryResult::Empty => {
            println!("  {} No data to export", "⚠".yellow());
            return Ok(());
        }
    }
    
    writer.flush()?;
    
    println!("{} Exported {} rows to {}", 
        "✓".green().bold(), 
        total_rows.to_string().bright_white(), 
        output_path.bright_green()
    );
    
    Ok(())
}

pub async fn import_from_csv(
    client: &mut SnowflakeApi,
    file_path: &str,
    table_name: &str,
    create_table: bool,
    truncate_table: bool,
    skip_header: bool,
) -> Result<()> {
    println!("{} Importing CSV to Snowflake...", "→".bright_blue());
    println!("  File: {}", file_path.bright_white());
    println!("  Table: {}", table_name.bright_green());
    
    // Open CSV file
    let file = File::open(file_path)
        .context(format!("Failed to open CSV file: {}", file_path))?;
    let mut reader = csv::Reader::from_reader(file);
    
    // Get headers
    let headers = reader.headers()?.clone();
    let column_names: Vec<String> = headers.iter().map(|h| h.to_string()).collect();
    
    println!("  Columns: {}", column_names.join(", ").dimmed());
    
    // Create table if requested
    if create_table {
        println!("  Creating table...");
        
        // Infer schema from first few rows
        let create_sql = format!(
            "CREATE TABLE IF NOT EXISTS {} ({})",
            table_name,
            column_names.iter()
                .map(|col| format!("{} VARCHAR", col))
                .collect::<Vec<_>>()
                .join(", ")
        );
        
        client.exec(&create_sql).await
            .context("Failed to create table")?;
        
        println!("  {} Table created/verified", "✓".green());
    }
    
    // Truncate table if requested
    if truncate_table {
        println!("  Truncating table...");
        let truncate_sql = format!("TRUNCATE TABLE {}", table_name);
        client.exec(&truncate_sql).await
            .context("Failed to truncate table")?;
        println!("  {} Table truncated", "✓".green());
    }
    
    // Prepare for batch insert
    let mut batch = Vec::new();
    let batch_size = 1000;
    let mut total_rows = 0usize;
    
    let progress = ProgressBar::new_spinner();
    progress.set_style(ProgressStyle::default_spinner()
        .template("{spinner:.green} Inserting... {pos} rows")
        .unwrap());
    progress.enable_steady_tick(Duration::from_millis(100));
    
    // Read and insert data
    for result in reader.records() {
        let record = result?;
        
        // Build values for this row
        let values: Vec<String> = record.iter()
            .map(|v| {
                if v.is_empty() {
                    "NULL".to_string()
                } else {
                    format!("'{}'", v.replace("'", "''"))
                }
            })
            .collect();
        
        batch.push(format!("({})", values.join(", ")));
        
        // Insert batch when it reaches the size limit
        if batch.len() >= batch_size {
            let insert_sql = format!(
                "INSERT INTO {} ({}) VALUES {}",
                table_name,
                column_names.join(", "),
                batch.join(", ")
            );
            
            client.exec(&insert_sql).await
                .context("Failed to insert batch")?;
            
            total_rows += batch.len();
            progress.set_position(total_rows as u64);
            batch.clear();
        }
    }
    
    // Insert remaining rows
    if !batch.is_empty() {
        let insert_sql = format!(
            "INSERT INTO {} ({}) VALUES {}",
            table_name,
            column_names.join(", "),
            batch.join(", ")
        );
        
        client.exec(&insert_sql).await
            .context("Failed to insert final batch")?;
        
        total_rows += batch.len();
    }
    
    progress.finish_and_clear();
    
    println!("{} Imported {} rows to {}", 
        "✓".green().bold(), 
        total_rows.to_string().bright_white(), 
        table_name.bright_green()
    );
    
    Ok(())
}