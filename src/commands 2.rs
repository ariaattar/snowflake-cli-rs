use anyhow::Result;
use snowflake_api::{SnowflakeApi, QueryResult};
use arrow_array::RecordBatch;
use arrow_array::cast::{as_string_array, as_primitive_array};
use arrow_array::types::{Int64Type, Float64Type};

pub async fn execute_query(client: &mut SnowflakeApi, query: &str, output_json: bool) -> Result<()> {
    let result = client.exec(query).await?;
    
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
        display_results(&result);
    }
    
    Ok(())
}

fn display_results(result: &QueryResult) {
    if result.is_empty() {
        println!("No results found.");
        return;
    }

    let batches = result.get_result();
    let total_rows: usize = batches.iter().map(|b| b.num_rows()).sum();
    
    for (batch_idx, batch) in batches.iter().enumerate() {
        if batch_idx == 0 {
            print_batch_table(batch, true);
        } else {
            print_batch_table(batch, false);
        }
    }
    
    println!("\nTotal rows: {}", total_rows);
}

fn display_results_json(result: &QueryResult) -> Result<()> {
    let batches = result.get_result();
    let mut all_rows = Vec::new();
    
    for batch in batches {
        let mut rows = convert_batch_to_json(batch)?;
        all_rows.append(&mut rows);
    }
    
    println!("{}", serde_json::to_string_pretty(&all_rows)?);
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
            let field = batch.schema().field(col_idx);
            let col_name = field.name();
            
            let value = if column.is_null(row_idx) {
                json!(null)
            } else if let Some(string_array) = column.as_any().downcast_ref::<arrow_array::StringArray>() {
                json!(string_array.value(row_idx))
            } else if let Some(int_array) = as_primitive_array::<Int64Type>(column).ok() {
                json!(int_array.value(row_idx))
            } else if let Some(float_array) = as_primitive_array::<Float64Type>(column).ok() {
                json!(float_array.value(row_idx))
            } else {
                json!(format!("{:?}", column.as_any()))
            };
            
            row.insert(col_name.to_string(), value);
        }
        
        rows.push(json!(row));
    }
    
    Ok(rows)
}

fn print_batch_table(batch: &RecordBatch, print_headers: bool) {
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
            } else if let Some(int_array) = as_primitive_array::<Int64Type>(column).ok() {
                int_array.value(row_idx).to_string()
            } else if let Some(float_array) = as_primitive_array::<Float64Type>(column).ok() {
                float_array.value(row_idx).to_string()
            } else {
                format!("{:?}", column.as_any())
            };
            
            row_data.push(value);
        }
        
        table_data.push(row_data);
    }
    
    print_table(&table_data, print_headers);
}

fn print_table(data: &[Vec<String>], with_header: bool) {
    if data.is_empty() {
        return;
    }
    
    let num_cols = data[0].len();
    let mut col_widths = vec![0; num_cols];
    
    for row in data {
        for (i, cell) in row.iter().enumerate() {
            col_widths[i] = col_widths[i].max(cell.len());
        }
    }
    
    let separator = "+-".to_string() + &col_widths.iter()
        .map(|w| "-".repeat(*w))
        .collect::<Vec<_>>()
        .join("-+-") + "-+";
    
    if with_header {
        println!("{}", separator);
    }
    
    for (i, row) in data.iter().enumerate() {
        print!("| ");
        for (j, cell) in row.iter().enumerate() {
            print!("{:width$} | ", cell, width = col_widths[j]);
        }
        println!();
        
        if with_header && i == 0 {
            println!("{}", separator);
        }
    }
    
    println!("{}", separator);
}