import os
import re
from pathlib import Path

# Get all tracked markdown files
md_files = """$(git ls-files '*.md')""".split('\n')

repo_root = Path(".")

# Pattern for relative links ](path)
link_pattern = r'\]\(([^)]+)\)'
# Pattern for backticked paths
backtick_pattern = r'`((?:docs|experiments|crates|bins|apps|python|data|third_party)/[^`]+\.(?:md|rs|py|toml|yaml|json|sh|onnx|tkb|safetensors))`'

dead_links = []

for md_file in md_files:
    if not md_file:
        continue
    
    # Skip historical directories in report
    skip_report = md_file.startswith("experiments/log/") or \
                  md_file.startswith("experiments/results/") or \
                  md_file.startswith("docs/history/")
    
    file_path = repo_root / md_file
    try:
        with open(file_path, 'r', encoding='utf-8') as f:
            content = f.read()
    except:
        continue
    
    lines = content.split('\n')
    
    for line_num, line in enumerate(lines, 1):
        # Check markdown links
        for match in re.finditer(link_pattern, line):
            link_target = match.group(1)
            # Skip external links and anchors
            if link_target.startswith(('http://', 'https://', '#', 'mailto:')):
                continue
            # Resolve relative path
            target_path = (file_path.parent / link_target).resolve()
            if not target_path.exists():
                if not skip_report:
                    dead_links.append(f"{md_file}:{line_num} -> {link_target}")
        
        # Check backticked paths
        for match in re.finditer(backtick_pattern, line):
            path_str = match.group(1)
            target_path = repo_root / path_str
            if not target_path.exists():
                if not skip_report:
                    dead_links.append(f"{md_file}:{line_num} -> `{path_str}`")

if dead_links:
    print("Dead links found:")
    for link in sorted(dead_links):
        print(link)
else:
    print("All markdown links OK")
