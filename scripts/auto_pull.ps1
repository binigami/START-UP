param(
    [ValidateRange(1, 86400)]
    [int]$IntervalSeconds = 180
)

$repoRoot = Split-Path -Parent $PSScriptRoot
$gitCommand = Get-Command git -ErrorAction Stop

function Restore-AutoPullStash {
    param([string]$GitPath, [string]$RepositoryRoot, [string]$StashHash)

    $stashes = & $GitPath -C $RepositoryRoot stash list --format='%gd%x09%H'
    if ($LASTEXITCODE -ne 0) {
        Write-Warning "Unable to locate the saved local changes. They remain in Git stash $StashHash."
        return
    }

    $matchingStash = @($stashes | Where-Object {
        $fields = $_ -split "`t", 2
        $fields.Count -eq 2 -and $fields[1] -eq $StashHash
    } | Select-Object -First 1)
    if ($matchingStash.Count -eq 0) {
        Write-Warning "Unable to locate the saved local changes. They remain in Git stash $StashHash."
        return
    }

    $stashSelector = ($matchingStash[0] -split "`t", 2)[0]
    & $GitPath -C $RepositoryRoot stash pop $stashSelector
    if ($LASTEXITCODE -ne 0) {
        Write-Warning "Could not restore local changes cleanly. They remain saved in Git stash $StashHash."
    }
}

function Invoke-AutoPullCheck {
    param([string]$GitPath, [string]$RepositoryRoot)

    & $GitPath -C $RepositoryRoot fetch --quiet
    if ($LASTEXITCODE -ne 0) {
        Write-Warning "Unable to fetch updates; will retry in $IntervalSeconds seconds."
        return
    }

    $behind = & $GitPath -C $RepositoryRoot rev-list --count 'HEAD..@{upstream}'
    if ($LASTEXITCODE -ne 0) {
        Write-Warning "Unable to compare with the upstream branch; will retry in $IntervalSeconds seconds."
        return
    }
    if ([int]$behind -eq 0) {
        return
    }

    $status = & $GitPath -C $RepositoryRoot status --porcelain --untracked-files=all
    if ($LASTEXITCODE -ne 0) {
        Write-Warning "Unable to check the Git worktree; will retry in $IntervalSeconds seconds."
        return
    }

    $stashRef = $null
    if ($status.Count -gt 0) {
        $stashToken = [guid]::NewGuid().ToString('N')
        $stashMessage = "VS Code auto-pull $stashToken"
        & $GitPath -C $RepositoryRoot stash push --include-untracked --message $stashMessage
        if ($LASTEXITCODE -ne 0) {
            Write-Warning "Unable to stash local changes; not pulling."
            return
        }

        $stashes = & $GitPath -C $RepositoryRoot stash list --format='%gd%x09%H%x09%gs'
        if ($LASTEXITCODE -ne 0) {
            Write-Warning "Unable to identify the saved local changes; not pulling."
            return
        }
        $matchingStash = @($stashes | Where-Object { $_ -like "*$stashToken*" } | Select-Object -First 1)
        if ($matchingStash.Count -eq 0) {
            Write-Warning "Unable to identify the saved local changes; not pulling."
            return
        }
        $stashRef = ($matchingStash[0] -split "`t", 3)[1]

        $remainingChanges = & $GitPath -C $RepositoryRoot status --porcelain --untracked-files=all
        if ($LASTEXITCODE -ne 0 -or $remainingChanges.Count -gt 0) {
            Write-Warning "The worktree is still not clean after stashing; not pulling."
            if ($stashRef) {
                Restore-AutoPullStash -GitPath $GitPath -RepositoryRoot $RepositoryRoot -StashHash $stashRef
            }
            return
        }
    }

    & $GitPath -C $RepositoryRoot merge --ff-only '@{upstream}'
    $mergeExitCode = $LASTEXITCODE

    if ($stashRef) {
        Restore-AutoPullStash -GitPath $GitPath -RepositoryRoot $RepositoryRoot -StashHash $stashRef
    }

    if ($mergeExitCode -ne 0) {
        Write-Warning "Auto-pull failed; will retry in $IntervalSeconds seconds."
    }
}

while ($true) {
    Invoke-AutoPullCheck -GitPath $gitCommand.Source -RepositoryRoot $repoRoot
    Start-Sleep -Seconds $IntervalSeconds
}
